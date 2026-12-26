//! Equalizer (gitea#428): the profiles are saved with the playback settings
//! (`set_playback_settings`); here the import of an AutoEQ profile, parsed on the Rust side so
//! that the UI has no rule of its own, and the gains heard while a slider moves (#364).

use tauri::State;

use super::super::{AppState, CmdResult};
use crate::i18n::tr;
use crate::player::eq::{self, EqProfile};
use crate::player::{Cmd, autoeq};

/// Parses the text of an AutoEQ "ParametricEQ.txt" (pasted, or read by the UI from a
/// chosen file). The returned profile has id 0 and an empty name, set by the UI.
#[tauri::command]
pub async fn parse_autoeq(text: String) -> CmdResult<EqProfile> {
    autoeq::parse(&text).map_err(|e| e.to_string())
}

/// Gains of a profile's filters while a slider moves, in the filters' order: heard at once on
/// the current track, neither saved nor given to the next one. `set_playback_settings` follows
/// on release.
#[tauri::command]
pub async fn preview_eq_gains(
    state: State<'_, AppState>,
    profile: u32,
    gains: Vec<f64>,
) -> CmdResult<()> {
    eq::check_gains(&gains).map_err(|e| e.to_string())?;
    state
        .player
        .send(Cmd::PreviewEqGains { profile, gains })
        .await
        .map_err(|_| tr("lecteur arrêté", "player stopped").to_owned())
}
