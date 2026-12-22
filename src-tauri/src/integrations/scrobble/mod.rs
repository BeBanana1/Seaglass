//! Scrobbling integrations: ListenBrainz (gitea#431) and Last.fm (#154).
//!
//! Both services share the queue worker, retry backoff, keyring storage, and refused-session
//! handling in `runner`. They are started together at launch and notified from `player::persist`.

pub mod lastfm;
pub mod listenbrainz;
mod runner;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tauri::AppHandle;
use tokio::sync::watch;

use crate::store::Store;
use crate::tidal::models::Track;

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// A failed submission, and what to do about it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SendError {
    /// Network, service unavailable, too many requests: retry (after the delay the service gives,
    /// if any).
    Retry(Option<Duration>),
    /// User token or session refused: send nothing more until the user reconnects.
    Unauthorized,
    /// Listen refused: sending it again as is would fail again.
    Rejected,
    /// Build API credentials invalid or suspended: stop sending without blaming the user.
    Stopped,
}

pub(crate) fn http_client() -> Result<reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .https_only(true)
                .timeout(HTTP_TIMEOUT)
                .user_agent(concat!("Seaglass/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| e.to_string())
        })
        .clone()
}

pub fn start(app: AppHandle, store: Option<Arc<Store>>, sign_ins: watch::Receiver<u64>) {
    listenbrainz::start(app.clone(), store.clone(), sign_ins.clone());
    lastfm::start(app, store, sign_ins);
}

pub fn now_playing(track: &Track) {
    listenbrainz::now_playing(track);
    lastfm::now_playing(track);
}

pub fn listened(store: &Store, track: &Track, started_at: i64) {
    listenbrainz::listened(store, track, started_at);
    lastfm::listened(store, track, started_at);
}
