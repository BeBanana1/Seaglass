//! TIDAL Rewind (#129): opens the user's Rewind in the system browser. The address comes
//! from the home feed (`tidal/rewind.rs`), checked there, never from the UI; it carries
//! the user's Rewind id, so it is neither logged nor put in an error message.

use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use super::{AppState, CmdResult};
use crate::i18n::tr;

#[tauri::command]
pub async fn open_rewind(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    let url = state.tidal.rewind_url();
    app.opener().open_url(url, None::<&str>).map_err(|_| {
        tracing::warn!("Rewind: browser not opened");
        tr(
            "Impossible d'ouvrir le navigateur",
            "Could not open the browser",
        )
        .to_owned()
    })
}
