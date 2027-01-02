//! Tauri commands: they validate the input then delegate to `tidal` or send a `Cmd`.

mod account;
pub mod auth;
pub mod blind_test;
pub mod blocks;
pub mod catalog;
pub mod changelog;
pub mod cleanup;
pub mod collection;
pub mod custom_smart_lists;
pub mod drive;
#[cfg(desktop)]
pub mod export;
pub mod feed;
pub mod feed_alerts;
pub mod folders;
pub(crate) mod handler;
pub mod handoff;
pub mod import;
pub mod jam;
pub mod lastfm;
pub mod later;
pub mod link;
pub mod listenbrainz;
pub mod logs;
#[cfg(desktop)]
pub mod mini_player;
pub mod play_history;
pub mod play_stats;
pub mod player;
pub mod project;
pub mod recap;
pub mod remote;
pub mod rewind;
pub mod search_history;
pub mod settings;
pub mod shortcuts;
pub mod smart_lists;
pub mod snapshots;
pub mod whats_new;
#[cfg(desktop)]
pub mod window;

use std::sync::Arc;

use tokio::sync::{mpsc, watch};

use crate::player::Cmd;
use crate::store::Store;
use crate::tidal::TidalClient;

pub struct AppState {
    pub tidal: Arc<TidalClient>,
    pub player: mpsc::Sender<Cmd>,
    pub player_changes: watch::Receiver<u64>,
    pub store: Option<Arc<Store>>,
}

pub(crate) type CmdResult<T> = Result<T, String>;

pub(crate) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
