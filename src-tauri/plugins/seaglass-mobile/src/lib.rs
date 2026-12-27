//! Seaglass native Android bridge (gitea#24). The Kotlin code lives in `android/`; the app
//! calls it from Rust, never from the UI (no command or permission exposed).

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "android")]
pub mod direct;

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "dev.seaglass.mobile";

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("seaglass-mobile")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            app.manage(Native(
                api.register_android_plugin(PLUGIN_IDENTIFIER, "SeaglassPlugin")?,
            ));
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

/// False between the activity's destruction (app swiped away from the recents) and the
/// window's reconstruction: set by the app (`android::keep_alive`).
static ACTIVITY: AtomicBool = AtomicBool::new(true);

/// Does the activity exist? The plugin's commands run in its `PluginManager`; without it,
/// wry panics (gitea#169).
pub fn set_activity(present: bool) {
    ACTIVITY.store(present, Ordering::Release);
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn require_activity() -> Result<(), String> {
    if ACTIVITY.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err("no activity (app closed): native command ignored".into())
    }
}

/// Access to the Kotlin code, managed by the app (`app.state::<Native<R>>()`).
#[cfg(target_os = "android")]
pub struct Native<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginArgs<'a> {
    url: &'a str,
    redirect_prefix: &'a str,
}

#[derive(Deserialize)]
struct LoginResult {
    /// Full redirect URL, or absent if the user closed the page.
    #[serde(default)]
    url: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(Serialize)]
struct ScanArgs<'a> {
    channel: &'a tauri::ipc::Channel,
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct ScanProgress {
    #[serde(default)]
    downloading: bool,
    #[serde(default)]
    percent: Option<u8>,
}

#[cfg(target_os = "android")]
#[derive(Serialize)]
struct InstallArgs<'a> {
    path: &'a str,
    channel: &'a tauri::ipc::Channel,
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct InstallRefused {
    reason: String,
}

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct Permission {
    granted: bool,
}

#[derive(Deserialize)]
struct ScanResult {
    /// Text read, or absent if the user backed out.
    #[serde(default)]
    text: Option<String>,
}

/// Start of the error of [`Native::scan_qr`] when no scanner is available (Google Play
/// services missing, disabled, invalid, or too old): `QrScanner.UNAVAILABLE` on the Kotlin side.
pub const SCANNER_UNAVAILABLE: &str = "scanner-unavailable";
/// Module download still in progress or timed out (`QrScanner.DOWNLOADING`).
pub const SCANNER_DOWNLOADING: &str = "scanner-downloading";
/// Module download or availability check failed (`QrScanner.DOWNLOAD_FAILED`).
pub const SCANNER_DOWNLOAD_FAILED: &str = "scanner-download-failed";
/// Other scan failure (`QrScanner.FAILED`, suffixed with the error code when available).
pub const SCANNER_FAILED: &str = "scanner-failed";

#[cfg(target_os = "android")]
impl<R: Runtime> Native<R> {
    /// Scans a QR code with Google's code scanner (#115, #178): its own camera screen, no
    /// camera permission in the app. Downloads the scanner module on demand via
    /// `ModuleInstallClient` when missing (sideloaded APK), streaming optional percentage
    /// updates through `on_progress`.
    /// Returns `None` if the user backs out, or an error prefixed with one of
    /// [`SCANNER_UNAVAILABLE`], [`SCANNER_DOWNLOADING`], [`SCANNER_DOWNLOAD_FAILED`], or
    /// [`SCANNER_FAILED`].
    pub async fn scan_qr(
        &self,
        on_progress: impl Fn(bool, Option<u8>) + Send + Sync + 'static,
    ) -> Result<Option<String>, String> {
        require_activity()?;
        let channel = tauri::ipc::Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(json) = body
                && let Ok(progress) = serde_json::from_str::<ScanProgress>(&json)
            {
                on_progress(progress.downloading, progress.percent);
            }
            Ok(())
        });
        self.0
            .run_mobile_plugin_async::<ScanResult>("scanQr", ScanArgs { channel: &channel })
            .await
            .map(|r| r.text)
            .map_err(|e| e.to_string())
    }

    /// Cancels an in-flight scanner module download before the camera opens (#178).
    pub async fn cancel_qr_scan(&self) -> Result<(), String> {
        self.call("cancelQrScan", ()).await
    }

    /// Android 17's local network permission (#385): asks for it if it is missing, and returns
    /// whether the app has it. Always `true` before Android 17. Whether it is granted, without
    /// asking: [`local_network_granted`].
    pub async fn request_local_network(&self) -> Result<bool, String> {
        require_activity()?;
        self.0
            .run_mobile_plugin_async::<Permission>("requestLocalNetwork", ())
            .await
            .map(|p| p.granted)
            .map_err(|e| e.to_string())
    }

    /// Hands the update APK at `path` to Android, and returns once its confirmation dialog is
    /// shown. `on_refused` gets the reason if Android's verification refuses the APK (#367),
    /// possibly after this has returned: `ApkInstaller.refusal` on the Kotlin side.
    pub async fn install_apk(
        &self,
        path: &str,
        on_refused: impl Fn(&str) + Send + Sync + 'static,
    ) -> Result<(), String> {
        let channel = tauri::ipc::Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(json) = body
                && let Ok(refused) = serde_json::from_str::<InstallRefused>(&json)
            {
                on_refused(&refused.reason);
            }
            Ok(())
        });
        let args = InstallArgs {
            path,
            channel: &channel,
        };
        self.call("installApk", args).await
    }

    /// Opens `url` in a full-screen WebView, without access to the app's IPC, and returns
    /// the URL of the first navigation that starts with `redirect_prefix` (blocked).
    /// `None` if the user closes the page (Back button).
    pub async fn login(&self, url: &str, redirect_prefix: &str) -> Result<Option<String>, String> {
        require_activity()?;
        self.0
            .run_mobile_plugin_async::<LoginResult>(
                "login",
                LoginArgs {
                    url,
                    redirect_prefix,
                },
            )
            .await
            .map(|r| r.url)
            .map_err(|e| e.to_string())
    }

    /// Calls a Kotlin plugin command that returns nothing: event channels (`engineStart`,
    /// `sessionStart`, at launch) and installing an update (`installApk`, from the UI).
    /// Refused without an activity; anything that can fire during playback goes through
    /// [`direct`]. The arguments follow the `@InvokeArg` classes of `SeaglassPlugin.kt`.
    pub async fn call(&self, command: &str, args: impl Serialize) -> Result<(), String> {
        require_activity()?;
        self.0
            .run_mobile_plugin_async::<serde::de::IgnoredAny>(command, args)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Does the app have Android 17's local network permission (#385)? Never asks for it, and needs
/// no activity. Blocking, never from the main thread.
#[cfg(target_os = "android")]
pub fn local_network_granted() -> Result<bool, String> {
    direct::call_blocking::<Permission>("localNetwork", serde_json::json!({})).map(|p| p.granted)
}

/// Shortcut: the app's native bridge.
#[cfg(target_os = "android")]
pub fn native<R: Runtime, M: Manager<R>>(manager: &M) -> tauri::State<'_, Native<R>> {
    manager.state::<Native<R>>()
}
