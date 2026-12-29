//! App updates (`tauri-plugin-updater` plugin).
//!
//! Check at startup then every 6 h. A newer version is downloaded
//! in the background (signature checked by the plugin), then the UI receives `update-ready`.
//! The user chooses "Install and restart" (`install_update`) or "Later":
//! the installation then happens when the app closes. Nothing is ever installed
//! without an action from them, and playback is never cut off on its own.
//!
//! `check_for_updates` (Settings button) runs the same check on demand. It
//! answers as soon as the manifest is read (gitea#187): the installer download (about forty
//! MB) goes on in the background and ends with `update-ready`.
//!
//! Linux (gitea#314): only from an AppImage (`APPIMAGE`, validated by Tauri). The plugin
//! rewrites that file, then the app restarts itself. Without an AppImage, it would take
//! the current executable as its target and replace the bare binary with an AppImage: updates
//! are disabled there (`supported`).
//!
//! macOS (#371): the plugin swaps the whole `.app` for the one in a signed `.app.tar.gz`, then the
//! app restarts itself. Where it cannot (`replaceable_app`), Settings says to move the app.
//!
//! Address (gitea#452): `latest.json` of the compiled folder (`servers::update_base`), absent from
//! `tauri.conf.json`. Public key (gitea#489): compiled too (`servers::updater_pubkey`,
//! passed to the plugin in `lib.rs`). Without an address or a key, nothing is checked. The periodic
//! check follows the "Automatic updates" switch; the button, always.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::i18n::tr;
use crate::mpv::process::ProcessGuard;

const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);
/// First check a little after startup, so as not to slow down the opening.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
/// Longest the exit waits for an installation in progress. Not without end: macOS may have to ask for
/// a password on the thread that waits.
const EXIT_WAIT: Duration = Duration::from_secs(15);
/// Override of the manifest URL (tests, another channel). In debug, without this variable,
/// no check is made.
const ENDPOINT_ENV: &str = "SEAGLASS_UPDATE_URL";

/// Manifest to read: `SEAGLASS_UPDATE_URL` at launch, otherwise `latest.json` of the
/// compiled folder (gitea#452). `None`: app compiled without updates (neither address nor public key).
fn endpoint() -> Option<String> {
    crate::servers::updater_pubkey()?;
    std::env::var(ENDPOINT_ENV)
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| crate::servers::update_base().map(|base| format!("{base}/latest.json")))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    /// Release notes (free text from the manifest).
    pub notes: Option<String>,
    /// True while the installer is downloading: `update-ready` will follow (gitea#187).
    pub downloading: bool,
}

impl UpdateInfo {
    fn of(update: &Update, downloading: bool) -> Self {
        Self {
            version: update.version.clone(),
            current_version: update.current_version.clone(),
            notes: update.body.clone(),
            downloading,
        }
    }
}

struct Pending {
    update: Update,
    bytes: Vec<u8>,
}

/// Update downloaded and verified, waiting for installation.
#[derive(Default)]
pub struct UpdateState {
    pending: Mutex<Option<Pending>>,
    /// Version being downloaded: never two downloads at once.
    downloading: Mutex<Option<UpdateInfo>>,
    /// Serializes the reading of the manifest between the background task and the button.
    checking: tokio::sync::Mutex<()>,
    /// Held while the app is being replaced: an exit in the middle could leave an AppImage half
    /// written (#456).
    installing: Mutex<()>,
}

impl UpdateState {
    fn info(&self) -> Option<UpdateInfo> {
        let guard = self.pending.lock().ok()?;
        guard.as_ref().map(|p| UpdateInfo::of(&p.update, false))
    }

    fn downloading(&self) -> Option<UpdateInfo> {
        self.downloading.lock().ok()?.clone()
    }

    fn set_downloading(&self, info: Option<UpdateInfo>) {
        if let Ok(mut slot) = self.downloading.lock() {
            *slot = info;
        }
    }

    fn take(&self) -> Option<Pending> {
        self.pending.lock().ok()?.take()
    }

    /// Waits at most `limit` for the installation in progress; `None` if it is not over.
    fn installation_over(&self, limit: Duration) -> Option<MutexGuard<'_, ()>> {
        let deadline = Instant::now() + limit;
        loop {
            match self.installing.try_lock() {
                Ok(guard) => return Some(guard),
                Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
                Err(TryLockError::WouldBlock) if Instant::now() >= deadline => return None,
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// When the app closes: installs the deferred update, without restarting the app.
    pub fn install_on_exit(&self) {
        let Some(_installing) = self.installation_over(EXIT_WAIT) else {
            tracing::warn!("closing while an update is being installed");
            return;
        };
        if let Some(p) = self.take() {
            tracing::info!("installing version {} on close", p.update.version);
            if let Err(e) = p.update.restart_after_install(false).install(&p.bytes) {
                tracing::error!("cannot install the update: {e}");
            }
        }
    }
}

/// True if the app can update itself: Windows (NSIS installer), Linux
/// launched from an AppImage, macOS from an app that can be replaced.
pub fn supported(app: &AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    return app.env().appimage.is_some();
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        std::env::current_exe().is_ok_and(|exe| replaceable_app(&exe))
    }
    #[cfg(windows)]
    {
        let _ = app;
        true
    }
}

/// macOS (#371): true if `exe` belongs to an app the plugin can replace. Not outside a `.app`
/// (`tauri dev`): the plugin would replace the build folder. Not in the two places macOS mounts
/// read-only: the disk image, where the app is at the root of a volume, and the copy it runs when
/// the app is opened from where the browser put it ("App Translocation").
#[cfg(any(target_os = "macos", test))]
fn replaceable_app(exe: &std::path::Path) -> bool {
    let bundle = exe
        .parent()
        .filter(|dir| dir.ends_with("Contents/MacOS"))
        .and_then(|dir| dir.parent()?.parent())
        .filter(|app| app.extension().is_some_and(|e| e == "app"));
    let Some(bundle) = bundle else {
        return false;
    };
    let folder = bundle.parent();
    let at_volume_root =
        folder.and_then(|dir| dir.parent()) == Some(std::path::Path::new("/Volumes"));
    !at_volume_root && !bundle.iter().any(|part| part == "AppTranslocation")
}

pub fn spawn(app: AppHandle, mpv: Arc<ProcessGuard>) {
    if !supported(&app) {
        tracing::info!(
            "automatic updates disabled: launched outside an AppImage (Linux), or from a place \
             where the app cannot be replaced (macOS)"
        );
        return;
    }
    if cfg!(debug_assertions) && std::env::var(ENDPOINT_ENV).is_err() {
        return;
    }
    let Some(endpoint) = endpoint() else {
        tracing::info!("updates absent: address or public key not compiled");
        return;
    };
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            // Setting reread on every round: it can change while the app runs.
            if crate::servers::auto_updates() {
                // The download started by `check` itself emits `update-ready`.
                if let Err(e) = check(&app, &endpoint, &mpv).await {
                    tracing::warn!("update check: {e}");
                }
            }
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });
}

/// Reads the manifest. A newer version, neither ready nor already downloading, is
/// downloaded in the background (then `update-ready`). Returns the state of the update
/// (ready, or downloading), `None` if the app is up to date.
async fn check(
    app: &AppHandle,
    endpoint: &str,
    mpv: &Arc<ProcessGuard>,
) -> Result<Option<UpdateInfo>, String> {
    let state = app.state::<UpdateState>();
    let _checking = state.checking.lock().await;
    let url = endpoint
        .parse()
        .map_err(|e| format!("invalid manifest address: {e}"))?;
    let builder = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?;
    // The installer closes the app through `std::process::exit`: what an exit does (queue saved,
    // gitea#260, mpv stopped, Jam closed, #449) must be done before. Nothing is left to do of it
    // when the update is installed on exit.
    let mpv = Arc::clone(mpv);
    let handle = app.clone();
    let updater = builder
        .on_before_exit(move || crate::put_away(&handle, &mpv))
        .build()
        .map_err(|e| e.to_string())?;

    let update = match updater.check().await {
        Ok(update) => update,
        // Version published without this platform (Windows-only release, for example):
        // nothing to install here, not an error to show.
        Err(tauri_plugin_updater::Error::TargetNotFound(target)) => {
            tracing::info!("manifest has no {target} entry: no update for this platform");
            None
        }
        Err(e) => return Err(e.to_string()),
    };
    let Some(update) = update else {
        // A version that is ready but was removed from the manifest stays installable.
        return Ok(state.info());
    };
    if let Some(info) = state.info().filter(|i| i.version == update.version) {
        return Ok(Some(info));
    }
    // Whatever its version: of two downloads at once, the older one could end last and replace the
    // other (#456). The next check finds the newer version.
    if let Some(info) = state.downloading() {
        return Ok(Some(info));
    }
    let info = UpdateInfo::of(&update, true);
    state.set_downloading(Some(info.clone()));
    tracing::info!("version {} available, downloading", update.version);
    tauri::async_runtime::spawn(download(app.clone(), update));
    Ok(Some(info))
}

/// Downloads the installer, then keeps it and emits `update-ready` (`update-failed` with the
/// message on failure: the Settings page waits for the end of a requested download).
async fn download(app: AppHandle, update: Update) {
    let state = app.state::<UpdateState>();
    // `download` checks the signature: bytes not signed by our key are refused.
    let result = update.download(|_, _| {}, || {}).await;
    state.set_downloading(None);
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::warn!("download of version {}: {e}", update.version);
            let _ = app.emit("update-failed", e.to_string());
            return;
        }
    };
    tracing::info!(
        "version {} ready ({} bytes, signature verified)",
        update.version,
        bytes.len()
    );
    if let Ok(mut slot) = state.pending.lock() {
        *slot = Some(Pending { update, bytes });
    }
    if let Some(info) = state.info() {
        let _ = app.emit("update-ready", info);
    }
}

/// On-demand check, returned as soon as the manifest is read: the ready update (new
/// or deferred, re-emitted as `update-ready` so that the install offer
/// reappears), downloading (`downloading`, `update-ready` will follow), or `None` if
/// the app is up to date.
#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    mpv: State<'_, Arc<ProcessGuard>>,
) -> Result<Option<UpdateInfo>, String> {
    if !supported(&app) {
        return Err(tr(
            "cette version de l'app ne se met pas à jour toute seule",
            "this build of the app does not update itself",
        )
        .into());
    }
    let endpoint = endpoint().ok_or_else(|| {
        tr(
            "cette version de l'app n'a pas de serveur de mises à jour",
            "this build of the app has no update server",
        )
        .to_owned()
    })?;
    let info = check(&app, &endpoint, &mpv).await?;
    if let Some(info) = info.as_ref().filter(|i| !i.downloading) {
        let _ = app.emit("update-ready", info);
    }
    Ok(info)
}

/// True if Settings can offer to check for updates (see `supported`).
#[tauri::command]
pub fn updates_available(app: AppHandle) -> bool {
    supported(&app)
}

#[tauri::command]
pub fn update_status(state: State<'_, UpdateState>) -> Option<UpdateInfo> {
    state.info()
}

/// Installs right away. Windows: the installer closes the app then restarts it. Linux and macOS:
/// the AppImage or the `.app` is replaced, then the app restarts (queue saved and mpv stopped by
/// `RunEvent::Exit`, as on close).
///
/// On its own thread: unpacking and writing the new app takes a few seconds, during which the window
/// must not freeze (#456).
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || install_pending(&handle))
        .await
        .map_err(|e| e.to_string())??;
    #[cfg(not(windows))]
    app.request_restart();
    Ok(())
}

fn install_pending(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<UpdateState>();
    let _installing = state
        .installing
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let pending = state
        .take()
        .ok_or_else(|| tr("aucune mise à jour prête", "no update ready").to_owned())?;
    if let Err(e) = pending.update.install(&pending.bytes) {
        let message = install_error(app, e);
        // Kept: after moving the AppImage, a new attempt downloads nothing again. Unless a newer
        // version became ready meanwhile.
        if let Ok(mut slot) = state.pending.lock() {
            slot.get_or_insert(pending);
        }
        return Err(message);
    }
    Ok(())
}

/// Message of an installation failure. Linux: an AppImage stored in a folder without
/// write permission (`/opt`, read-only USB stick…) cannot be replaced. macOS: the plugin asks for
/// an administrator's password there; it answers `PermissionDenied` too when the user refuses.
fn install_error(app: &AppHandle, e: tauri_plugin_updater::Error) -> String {
    #[cfg(target_os = "linux")]
    if let tauri_plugin_updater::Error::Io(io) = &e
        && io.kind() == std::io::ErrorKind::PermissionDenied
    {
        let dir = app
            .env()
            .appimage
            .as_deref()
            .and_then(|p| std::path::Path::new(p).parent())
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        return crate::i18n::trf!(
            "impossible de remplacer l'AppImage : le dossier {} n'est pas modifiable. Télécharger la nouvelle version à la main, ou déplacer l'AppImage dans un dossier à soi",
            "cannot replace the AppImage: the folder {} is not writable. Download the new version manually, or move the AppImage to a folder you own",
            dir
        );
    }
    #[cfg(target_os = "macos")]
    if let tauri_plugin_updater::Error::Io(io) = &e
        && matches!(
            io.kind(),
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
        )
    {
        tracing::warn!("installing the update: {io}");
        return tr(
            "macOS n'a pas laissé remplacer Seaglass. Placer l'app dans le dossier Applications, ou télécharger la nouvelle version à la main",
            "macOS did not let Seaglass be replaced. Put the app in the Applications folder, or download the new version manually",
        )
        .into();
    }
    let _ = app;
    e.to_string()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_exit_waits_for_an_installation() {
        let state = Arc::new(UpdateState::default());
        assert!(state.installation_over(Duration::ZERO).is_some());
        let installing = Arc::clone(&state);
        let (started, wait_start) = std::sync::mpsc::channel();
        let installer = std::thread::spawn(move || {
            let _guard = installing.installing.lock().unwrap();
            started.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(200));
        });
        wait_start.recv().unwrap();
        assert!(state.installation_over(Duration::ZERO).is_none());
        assert!(state.installation_over(Duration::from_secs(10)).is_some());
        installer.join().unwrap();
    }

    #[test]
    fn a_mac_app_is_replaced_only_where_it_can_be() {
        let replaceable = |app: &str| replaceable_app(Path::new(app));
        assert!(replaceable(
            "/Applications/Seaglass.app/Contents/MacOS/seaglass"
        ));
        assert!(replaceable(
            "/Users/me/Applications/Seaglass.app/Contents/MacOS/seaglass"
        ));
        // On another disk, but not at its root.
        assert!(replaceable(
            "/Volumes/Disk/Apps/Seaglass.app/Contents/MacOS/seaglass"
        ));
        // Opened from the disk image.
        assert!(!replaceable(
            "/Volumes/Seaglass/Seaglass.app/Contents/MacOS/seaglass"
        ));
        // Opened from the downloads folder.
        assert!(!replaceable(
            "/private/var/folders/ab/cd/T/AppTranslocation/0A1B/d/Seaglass.app/Contents/MacOS/seaglass"
        ));
        // `tauri dev`.
        assert!(!replaceable(
            "/src/seaglass/src-tauri/target/debug/seaglass"
        ));
    }
}
