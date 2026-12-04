//! Settings › Application › Last.fm (#154): availability, desktop auth flow, connected
//! account, removal. Everything goes through `integrations::scrobble::lastfm`.

use tauri::AppHandle;

use super::CmdResult;
use crate::integrations::scrobble::lastfm::{self, LastFmStatus};

#[tauri::command]
pub async fn lastfm_available() -> CmdResult<bool> {
    Ok(lastfm::available())
}

#[tauri::command]
pub async fn lastfm_status() -> CmdResult<LastFmStatus> {
    Ok(lastfm::status().await)
}

#[tauri::command]
pub async fn lastfm_auth_start(app: AppHandle) -> CmdResult<LastFmStatus> {
    lastfm::auth_start(&app).await
}

#[tauri::command]
pub async fn lastfm_auth_finish() -> CmdResult<LastFmStatus> {
    lastfm::auth_finish().await
}

#[tauri::command]
pub async fn lastfm_auth_cancel() -> CmdResult<LastFmStatus> {
    Ok(lastfm::auth_cancel().await)
}

#[tauri::command]
pub async fn lastfm_disconnect() -> CmdResult<LastFmStatus> {
    lastfm::disconnect().await
}
