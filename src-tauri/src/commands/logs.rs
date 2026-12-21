//! Logs and crash reports (gitea#192): read by the UI to be copied, never sent.

use super::{CmdResult, err};
use crate::logs;

/// Reads off the async workers: a synchronous command would run on the main thread, and
/// these read files (#269).
async fn blocking<T: Send + 'static>(read: fn() -> T) -> CmdResult<T> {
    tokio::task::spawn_blocking(read).await.map_err(err)
}

/// True only once if the previous launch crashed: the UI then offers the report.
#[tauri::command]
pub async fn take_crash_notice() -> CmdResult<bool> {
    blocking(logs::take_crash_notice).await
}

/// Report of the last crash (`null` if there is none).
#[tauri::command]
pub async fn last_crash_report() -> CmdResult<Option<String>> {
    blocking(logs::last_crash).await
}

/// End of this launch's log (`null` if the on-disk log is unavailable).
#[tauri::command]
pub async fn current_log() -> CmdResult<Option<String>> {
    blocking(logs::current_log).await
}

/// Opens the logs folder in the file explorer.
#[cfg(desktop)]
#[tauri::command]
pub fn open_log_dir(app: tauri::AppHandle) -> super::CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;

    let dir = logs::log_dir().ok_or_else(|| {
        crate::i18n::tr("Journal sur disque indisponible", "Log file unavailable").to_owned()
    })?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(super::err)
}
