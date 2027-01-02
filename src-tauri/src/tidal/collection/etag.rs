//! ETag of a playlist (#546): every change sends the one it starts from, is tried again when it was
//! refused as stale, then waits for the new one (`versions.rs`).

use serde::Deserialize;

use super::super::api::{API_V1, Call};
use super::super::models::ListVersion;
use super::super::versions::{self, ATTEMPTS as VERSION_ATTEMPTS, DELAY as VERSION_DELAY};
use super::super::{Result, TidalClient, TidalError};

/// Attempts of a playlist change refused for a stale ETag.
pub(super) const STALE_ATTEMPTS: usize = 3;
pub(super) const STALE_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

/// Retries a change (ETag read included) refused with a 412. Right after a write,
/// `playlists/{uuid}` sometimes still returns the old ETag (seen on 2026-11-05, gitea#201: two
/// writes in a row failed); a few hundred ms are enough. A macro rather than a function
/// taking an async closure: that one broke the `Send` inference of the Tauri commands.
macro_rules! retry_stale {
    ($op:expr) => {{
        let mut attempt = 1;
        loop {
            match $op {
                Err($crate::tidal::TidalError::Api { status: 412, .. })
                    if attempt < $crate::tidal::collection::etag::STALE_ATTEMPTS =>
                {
                    tracing::debug!("stale ETag, new attempt ({attempt})");
                    tokio::time::sleep($crate::tidal::collection::etag::STALE_DELAY).await;
                    attempt += 1;
                }
                other => break other.map_err($crate::tidal::collection::etag::stale_to_conflict),
            }
        }
    }};
}

impl TidalClient {
    /// Version whose ETag goes with a change: never older than the last version seen after one of the
    /// app's writes (`versions.rs`); a replica lagging behind is read again.
    pub(super) async fn fresh_version(&self, uuid: &str) -> Result<ListVersion> {
        for _ in 0..VERSION_ATTEMPTS {
            let version = self.playlist_version(uuid).await?;
            if !self.versions.is_stale(uuid, &version.etag) {
                return Ok(version);
            }
            tracing::debug!("ETag behind the last write, read again");
            tokio::time::sleep(VERSION_DELAY).await;
        }
        Err(stale_to_conflict(TidalError::Api {
            status: 412,
            message: String::new(),
        }))
    }

    /// After a write sent with `before`: waits to see the new version and keeps it, so the
    /// next change does not start from an older state.
    pub(super) async fn settle(&self, uuid: &str, before: &str) {
        for _ in 0..VERSION_ATTEMPTS {
            match self.playlist_version(uuid).await {
                Ok(after) if versions::is_newer(&after.etag, before) => {
                    self.versions.note(uuid, &after.etag);
                    return;
                }
                Ok(_) => tokio::time::sleep(VERSION_DELAY).await,
                Err(e) => {
                    tracing::debug!("unreadable version after the write: {e}");
                    return;
                }
            }
        }
        tracing::debug!("new playlist version not visible yet");
    }

    /// Current version of the playlist, whose ETag is required by every change. The number of
    /// tracks comes in the same answer, so it is the one of that ETag.
    pub(in crate::tidal) async fn playlist_version(&self, uuid: &str) -> Result<ListVersion> {
        let path = format!("playlists/{uuid}");
        let resp = self.call(&Call::get(API_V1, &path, &[])).await?;
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| TidalError::Decode(format!("{path}: no ETag")))?;
        // Only of use when an answer is lost (`lost.rs`): a change can do without it.
        let count = match resp.json::<RawSize>().await {
            Ok(size) => size.count(),
            Err(e) => {
                tracing::debug!("size of the playlist not read: {}", e.without_url());
                None
            }
        };
        Ok(ListVersion { etag, count })
    }
}

pub(super) fn stale_to_conflict(e: TidalError) -> TidalError {
    match e {
        TidalError::Api { status: 412, .. } => TidalError::Conflict(
            crate::i18n::tr(
                "la playlist a été modifiée ailleurs, réessayez",
                "the playlist was changed elsewhere, try again",
            )
            .into(),
        ),
        other => other,
    }
}

/// `playlists/{uuid}`: only its size.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSize {
    number_of_tracks: Option<u32>,
    #[serde(default)]
    number_of_videos: u32,
}

impl RawSize {
    fn count(&self) -> Option<u32> {
        self.number_of_tracks?.checked_add(self.number_of_videos)
    }
}
