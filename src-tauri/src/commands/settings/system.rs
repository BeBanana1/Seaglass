//! What the system allows: platform, launch at startup (the registry's `Run` key), Discord
//! presence and exclusive mode.

use serde::Serialize;
use tauri::AppHandle;
#[cfg(desktop)]
use tauri_plugin_autostart::ManagerExt;

use super::super::CmdResult;
#[cfg(desktop)]
use super::super::err;
use crate::player::ExclusiveSupport;

/// The app's platform, so the UI picks its layout (touch on Android), its keys (⌘ on macOS, #371)
/// and hides settings that do not apply. Decided at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    #[cfg(all(desktop, not(target_os = "macos")))]
    Desktop,
    #[cfg(target_os = "macos")]
    MacOs,
    #[cfg(mobile)]
    Android,
}

#[tauri::command]
pub async fn platform() -> CmdResult<Platform> {
    #[cfg(all(desktop, not(target_os = "macos")))]
    return Ok(Platform::Desktop);
    #[cfg(target_os = "macos")]
    return Ok(Platform::MacOs);
    #[cfg(mobile)]
    Ok(Platform::Android)
}

/// Actual state of the launch at startup, read from the system on every call: it may have
/// been changed elsewhere (Task Manager), so nothing is kept in the database.
/// Always false on Android, which has no launch at startup.
#[tauri::command]
pub async fn autostart_enabled(app: AppHandle) -> CmdResult<bool> {
    #[cfg(desktop)]
    return app.autolaunch().is_enabled().map_err(err);
    #[cfg(mobile)]
    {
        let _ = app;
        Ok(false)
    }
}

/// True if the Discord presence can be offered (gitea#215): desktop, Discord application id
/// built in or given at launch.
#[tauri::command]
pub async fn discord_available() -> CmdResult<bool> {
    #[cfg(desktop)]
    return Ok(crate::integrations::discord::client_id().is_some());
    #[cfg(mobile)]
    Ok(false)
}

/// Outputs that exclusive mode can be offered for (gitea#245, gitea#17, #371).
#[tauri::command]
pub async fn exclusive_support() -> CmdResult<ExclusiveSupport> {
    Ok(ExclusiveSupport::here())
}

/// Turns the launch at startup on or off, then returns the state read back.
#[cfg(desktop)]
#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> CmdResult<bool> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(err)?;
    } else {
        manager.disable().map_err(err)?;
    }
    manager.is_enabled().map_err(err)
}

/// A `Run` entry created by a version older than gitea#83 lacks `--minimized`: rewritten at
/// launch if it is on (turned off in the Task Manager, it is not touched).
#[cfg(desktop)]
pub(crate) fn refresh_autostart(app: &AppHandle) {
    // End-to-end tests (#111): the entry is shared with the installed app, never touched.
    if cfg!(feature = "e2e") {
        return;
    }
    let manager = app.autolaunch();
    if manager.is_enabled().unwrap_or(false)
        && let Err(e) = manager.enable()
    {
        tracing::warn!("launch at startup not updated: {e}");
    }
}
