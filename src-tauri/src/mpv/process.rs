//! Starting mpv with a config kept apart from the user's own.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use tokio::process::{Child, Command};

use super::device::{AO, AUTO};
use super::{CacheSize, MpvError, Result};

/// `CREATE_NO_WINDOW`: no console opening next to the app.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Name of the mpv executable shipped by the installer, next to the app's.
#[cfg(windows)]
const BUNDLED_MPV: &str = "mpv.exe";
#[cfg(not(any(windows, target_os = "macos")))]
const BUNDLED_MPV: &str = "mpv";
/// On macOS (#371), in a folder of its own with its libraries: next to the app's executable, in
/// `Contents/MacOS`, macOS would take mpv for a second Seaglass.
#[cfg(target_os = "macos")]
const BUNDLED_MPV: &str = "../Helpers/mpv/mpv";

/// Start of the pipe's or socket's name, short on macOS (#371) to fit in [`MAX_SOCKET_PATH`]: its
/// per-user temporary folder (`/var/folders/…/T/`) already takes 49 bytes.
#[cfg(not(target_os = "macos"))]
const PIPE_PREFIX: &str = "seaglass-mpv-";
#[cfg(target_os = "macos")]
const PIPE_PREFIX: &str = "sg-";

/// Longest socket path, in bytes, that mpv accepts (`ipc-unix.c`): one less than the system, whose
/// field holds 104 bytes on macOS and 108 on Linux, final zero included.
#[cfg(not(windows))]
const MAX_SOCKET_PATH: usize = if cfg!(target_os = "macos") { 102 } else { 106 };

static PIPE_SEQ: AtomicU64 = AtomicU64::new(0);

/// `<pid>-<seq>-<128 random bits>`, generated per spawn so a restarted mpv never collides
/// with a closing pipe/socket, and another process cannot predict the path.
fn new_pipe_id() -> String {
    let seq = PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
    // A socket path is short of room (#547): 22 characters instead of 32. Not for Windows' pipes,
    // whose names ignore the case.
    #[cfg(not(windows))]
    let random = {
        use base64::Engine as _;
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 16]>())
    };
    #[cfg(windows)]
    let random = super::serve::random_token();
    format!("{}-{seq}-{random}", std::process::id())
}

/// Fresh IPC pipe path for one mpv launch, shared by `spawn` and `ipc::connect`.
#[cfg(windows)]
pub fn new_pipe_name() -> String {
    format!(r"\\.\pipe\{PIPE_PREFIX}{}", new_pipe_id())
}

/// Outside Windows, mpv expects the path of a Unix socket, preferably in `XDG_RUNTIME_DIR`.
#[cfg(not(windows))]
pub fn new_pipe_name() -> String {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    socket_path(&dir, &format!("{PIPE_PREFIX}{}.sock", new_pipe_id()))
        .to_string_lossy()
        .into_owned()
}

/// `name` in `dir`, or in `/tmp` if the path would be too long (#547): a custom `TMPDIR`.
/// Everyone can list `/tmp`, unlike the usual folders: there, the file's permissions alone keep
/// other accounts out (mpv's `fchmod` on Linux, the `umask` on macOS, 022 by default).
#[cfg(not(windows))]
fn socket_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if path.as_os_str().len() <= MAX_SOCKET_PATH {
        path
    } else {
        Path::new("/tmp").join(name)
    }
}

/// `SEAGLASS_MPV_PATH`, otherwise the mpv installed with the app. On Windows, the fallback
/// to the `mpv` in `PATH` only exists in debug (gitea#261): in an installed build, Windows would
/// also search the current folder, and an `mpv.exe` placed there would start instead of
/// the installer's. On Linux (gitea#17), mpv comes from the system and `execvp` only searches
/// `PATH`: the fallback also applies in release. On macOS (#371), mpv is bundled in the `.app`; the
/// fallback is for a build started from a terminal, since an app opened from the Finder does not
/// have Homebrew's folder in its `PATH`.
fn executable() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("SEAGLASS_MPV_PATH") {
        return Ok(PathBuf::from(path));
    }
    match bundled() {
        Some(path) => Ok(path),
        None if cfg!(any(debug_assertions, not(windows))) => Ok(PathBuf::from("mpv")),
        None => Err(MpvError::Missing),
    }
}

/// The mpv installed with the app, if there is one.
fn bundled() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(BUNDLED_MPV)))
        .filter(|bundled| bundled.is_file())
}

/// True if `spawn` starts the mpv installed with the app: the installer's on Windows (x86-64-v3
/// build, see `cpu.rs`), the one inside the `.app` on macOS.
pub fn is_bundled() -> bool {
    std::env::var_os("SEAGLASS_MPV_PATH").is_none() && bundled().is_some()
}

/// True if `spawn` fails for lack of mpv: a release build with no bundled mpv nor
/// `SEAGLASS_MPV_PATH` (gitea#261).
pub fn is_missing() -> bool {
    matches!(executable(), Err(MpvError::Missing))
}

/// Starts mpv in idle mode, with the cache size, the output device (`None` = the system's
/// default device) and the exclusive mode (gitea#245) chosen in the settings. The player fixes a
/// missing device as soon as the first list arrives, before any playback.
pub fn spawn(
    conf: &Path,
    cache: CacheSize,
    audio_device: Option<&str>,
    exclusive: bool,
    pipe_name: &str,
) -> Result<ActiveProcess> {
    let exe = executable()?;
    // The name only: the folder holds the session's user name.
    tracing::info!(
        "mpv: {} ({})",
        exe.file_name().unwrap_or_default().to_string_lossy(),
        if is_bundled() { "bundled" } else { "installed" }
    );
    let mut cmd = Command::new(exe);
    cmd.arg("--no-config")
        .arg(format!("--include={}", conf.display()))
        .args([
            "--idle=yes",
            "--no-video",
            "--no-terminal",
            "--gapless-audio=weak",
            "--prefetch-playlist=yes",
        ])
        .arg(format!("--ao={AO}"))
        .args(cache.args())
        .arg(format!("--audio-device={}", audio_device.unwrap_or(AUTO)))
        .arg(super::exclusive::arg(exclusive))
        .arg(format!("--input-ipc-server={pipe_name}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    #[cfg(target_os = "linux")]
    {
        die_with_parent(&mut cmd);
        clean_appimage_env(&mut cmd);
    }
    #[cfg(target_os = "macos")]
    let lifeline = super::lifeline::Lifeline::attach(&mut cmd)
        .inspect_err(|e| tracing::warn!("mpv could outlive a crash: {e}"))
        .ok();
    let child = cmd.spawn().map_err(MpvError::Spawn)?;
    #[cfg(windows)]
    if let Some(handle) = child.raw_handle() {
        super::job::adopt(handle);
    }
    Ok(ActiveProcess {
        child,
        #[cfg(not(windows))]
        socket: Some(pipe_name.to_owned()),
        #[cfg(target_os = "macos")]
        _lifeline: lifeline,
    })
}

/// Started from the AppImage (`APPDIR` set), the app would pass the AppImage's library
/// and plugin paths on to mpv, a system binary (gitea#320).
#[cfg(target_os = "linux")]
fn clean_appimage_env(cmd: &mut Command) {
    let Some(appdir) = std::env::var_os("APPDIR") else {
        return;
    };
    // Non-UTF-8 variables left as they are: the AppRun sets none.
    let vars = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
    let fixes = super::appimage_env::fixes(vars, &appdir.to_string_lossy());
    if !fixes.is_empty() {
        tracing::info!("mpv: {} AppImage variable(s) fixed", fixes.len());
    }
    for fix in fixes {
        match fix {
            super::appimage_env::Fix::Remove(key) => {
                cmd.env_remove(key);
            }
            super::appimage_env::Fix::Set(key, value) => {
                cmd.env(key, value);
            }
        }
    }
}

/// Linux equivalent of the Job Object (gitea#17): the kernel sends `SIGKILL` to mpv when the
/// app dies, crashes included. The signal follows the death of the *thread* that started
/// mpv: `spawn` is called from an async task, so a tokio worker thread that lives as long as
/// the app (never from `spawn_blocking`, whose threads stop after 10 s of inactivity).
#[cfg(target_os = "linux")]
fn die_with_parent(cmd: &mut Command) {
    use std::ffi::{c_int, c_ulong};

    unsafe extern "C" {
        fn prctl(option: c_int, ...) -> c_int;
    }
    const PR_SET_PDEATHSIG: c_int = 1;
    const SIGKILL: c_ulong = 9;
    const ESRCH: i32 = 3;

    let parent = std::process::id();
    // SAFETY: the closure runs between `fork` and `exec`; it only calls `prctl` and
    // `getppid` (safe after `fork`) and does not allocate. If the app died before `prctl`,
    // mpv was already reparented: the launch is abandoned.
    unsafe {
        cmd.pre_exec(move || {
            if prctl(
                PR_SET_PDEATHSIG,
                SIGKILL,
                0 as c_ulong,
                0 as c_ulong,
                0 as c_ulong,
            ) != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            if std::os::unix::process::parent_id() != parent {
                return Err(std::io::Error::from_raw_os_error(ESRCH));
            }
            Ok(())
        });
    }
}

/// Holds the mpv process so it can be stopped when the app closes.
///
/// Tauri exits the process without running destructors: `kill_on_drop` is not enough,
/// hence the explicit call to `kill` on `RunEvent::Exit` (and before an update is
/// installed). On a crash, the Job Object (`job.rs`) stops mpv, or
/// `PR_SET_PDEATHSIG` on Linux, or the connection of `lifeline.rs` on macOS (#371).
pub struct ActiveProcess {
    pub child: Child,
    #[cfg(not(windows))]
    socket: Option<String>,
    #[cfg(target_os = "macos")]
    _lifeline: Option<super::lifeline::Lifeline>,
}

#[derive(Default)]
pub struct ProcessGuard {
    child: Mutex<Option<ActiveProcess>>,
    /// Stop on purpose (app closing, update): mpv must not be restarted (gitea#255).
    closing: AtomicBool,
}

impl ProcessGuard {
    pub fn set(&self, mut next: ActiveProcess) -> bool {
        let Ok(mut slot) = self.child.lock() else {
            let _ = next.child.start_kill();
            #[cfg(not(windows))]
            if let Some(sock) = next.socket {
                let _ = std::fs::remove_file(sock);
            }
            return false;
        };
        // `kill` ran while this mpv was starting (the app closes): it stops at once
        // instead of outliving the app. Checked under the lock `terminate` takes (#269).
        if self.closing() {
            tracing::info!("mpv started while the app closes, stopped");
            let _ = next.child.start_kill();
            #[cfg(not(windows))]
            if let Some(sock) = next.socket {
                let _ = std::fs::remove_file(sock);
            }
            return false;
        }
        // Former process from before a restart, normally already stopped: its exit code
        // goes to the log (gitea#192), where an mpv crash stands out from a stop on purpose.
        if let Some(mut old) = slot.replace(next) {
            match old.child.try_wait() {
                Ok(Some(status)) => tracing::warn!("mpv had stopped ({status})"),
                Ok(None) => tracing::warn!("former mpv still running, stopped"),
                Err(e) => tracing::warn!("cannot read the former mpv's state: {e}"),
            }
            let _ = old.child.start_kill();
            #[cfg(not(windows))]
            if let Some(sock) = old.socket {
                let _ = std::fs::remove_file(sock);
            }
        }
        true
    }

    /// Final stop: the app closing or an update being installed.
    pub fn kill(&self) {
        self.closing.store(true, Ordering::SeqCst);
        self.terminate();
    }

    /// Stops mpv without closing the app: it no longer answers, the actor will restart it (gitea#255).
    pub fn terminate(&self) {
        let Ok(mut slot) = self.child.lock() else {
            return;
        };
        if let Some(mut active) = slot.take() {
            if let Err(e) = active.child.start_kill() {
                tracing::warn!("cannot stop mpv: {e}");
            }
            #[cfg(not(windows))]
            if let Some(sock) = active.socket {
                let _ = std::fs::remove_file(sock);
            }
        }
    }

    /// The process stopped, by itself or on purpose: it will not open its pipe anymore.
    pub fn has_exited(&self) -> bool {
        let Ok(mut slot) = self.child.lock() else {
            return true;
        };
        slot.as_mut()
            .is_none_or(|active| matches!(active.child.try_wait(), Ok(Some(_))))
    }

    pub fn closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A process handed over after `kill` is stopped, not kept (#269).
    #[tokio::test]
    async fn a_launch_finishing_after_kill_is_stopped() {
        let guard = ProcessGuard::default();
        guard.kill();
        #[cfg(windows)]
        let mut cmd = Command::new("ping");
        #[cfg(windows)]
        cmd.args(["-n", "30", "127.0.0.1"]);
        #[cfg(not(windows))]
        let mut cmd = Command::new("sleep");
        #[cfg(not(windows))]
        cmd.arg("30");
        let child = cmd
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        assert!(!guard.set(ActiveProcess {
            child,
            #[cfg(not(windows))]
            socket: Some(new_pipe_name()),
            #[cfg(target_os = "macos")]
            _lifeline: None,
        }));
        assert!(guard.child.lock().unwrap().is_none());
    }

    /// The player waits for the pipe of an mpv that still runs only (#455).
    #[tokio::test]
    async fn an_mpv_that_stopped_is_not_waited_for() {
        let guard = ProcessGuard::default();
        assert!(guard.has_exited(), "stopped on purpose");
        #[cfg(windows)]
        let mut cmd = Command::new("cmd");
        #[cfg(windows)]
        cmd.args(["/c", "set /p x="]);
        #[cfg(not(windows))]
        let mut cmd = Command::new("cat");
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        assert!(guard.set(ActiveProcess {
            child,
            #[cfg(not(windows))]
            socket: None,
            #[cfg(target_os = "macos")]
            _lifeline: None,
        }));
        assert!(!guard.has_exited());

        // It ends with its input.
        drop(stdin);
        let start = std::time::Instant::now();
        let (events, _rx) = tokio::sync::mpsc::channel(1);
        let exited = || guard.has_exited();
        let pipe = new_pipe_name();
        assert!(
            crate::mpv::ipc::connect(events, &pipe, exited)
                .await
                .is_err()
        );
        assert!(guard.has_exited());
        assert!(start.elapsed() < std::time::Duration::from_secs(4));
    }

    #[test]
    fn pipe_name_is_unique_and_unguessable() {
        let a = new_pipe_name();
        let b = new_pipe_name();
        assert_ne!(a, b);
        let pid = std::process::id().to_string();
        let suffix = a.split(&format!("{PIPE_PREFIX}{pid}-")).nth(1).unwrap();
        // Sequence number, dash, then 128 bits: in base64url, or in hexadecimal on Windows.
        let random = if cfg!(windows) { 32 } else { 22 };
        assert!(suffix.len() >= 2 + random, "{a}");
    }

    /// The system accepts the path: too long, mpv could not create its socket (#371).
    #[cfg(not(windows))]
    #[test]
    fn socket_path_is_short_enough() {
        let path = new_pipe_name();
        let socket = std::os::unix::net::UnixListener::bind(&path);
        let _ = std::fs::remove_file(&path);
        assert!(socket.is_ok(), "{path} ({} bytes): {socket:?}", path.len());
        assert!(path.len() <= MAX_SOCKET_PATH, "{path}");
    }

    #[cfg(not(windows))]
    #[test]
    fn a_folder_too_long_for_a_socket_is_left_for_tmp() {
        let name = "sg-1-0-x.sock";
        let longest = format!("/{}", "a".repeat(MAX_SOCKET_PATH - name.len() - 2));
        let path = socket_path(Path::new(&longest), name);
        assert_eq!(path.as_os_str().len(), MAX_SOCKET_PATH);
        assert!(path.starts_with(&longest));
        assert_eq!(
            socket_path(Path::new(&format!("{longest}a")), name),
            Path::new("/tmp").join(name)
        );
    }
}
