//! Writes to the user's library: playlists here, favorites (gitea#4, gitea#81) in `favorites.rs`.
//! Checked on a real account by `cargo test live_collection -- --ignored --nocapture`.
//!
//! - Favorites (gitea#4, gitea#81): GET v1 `users/{id}/favorites/ids` (every id, as strings), POST
//!   `users/{id}/favorites/{tracks,albums,artists,playlists}` (`trackIds`, `albumIds`,
//!   `artistIds`, `uuids`), DELETE `…/<type>/{id}`. Mixes (gitea#204): GET v2
//!   `favorites/mixes/ids`, PUT v2 `favorites/mixes/add` / `remove` (`mixIds` in the query).
//! - Playlist: created with PUT v2 `my-collection/playlists/folders/create-playlist`,
//!   deleted with PUT v2 `my-collection/playlists/folders/remove` (`trns=trn:playlist:<uuid>`).
//! - A playlist's tracks: POST v1 `playlists/{uuid}/items` (answer `addedItemIds`), DELETE
//!   `…/items/{index}`, POST `…/items/{index}` (`toIndex`, move, gitea#201), with the ETag of
//!   `playlists/{uuid}` as `If-None-Match`. Title and description: POST v1
//!   `playlists/{uuid}` (gitea#201).
//! - Batch writes of the multiple selection (gitea#332): `batch.rs`. "Replace" of a clean-up
//!   (gitea#382): `replace.rs`. A change whose answer was lost (#450): `lost.rs`.

use reqwest::Method;
use serde::Deserialize;

use super::api::{API_V1, API_V2, Call};
use super::models::{ListOp, ListVersion, PlaylistSummary, TrackId};
use super::versions;
use super::{Result, TidalClient, TidalError};

/// Attempts of a playlist change refused for a stale ETag.
const STALE_ATTEMPTS: usize = 3;
const STALE_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

/// Retries a change (ETag read included) refused with a 412. Right after a write,
/// `playlists/{uuid}` sometimes still returns the old ETag (seen on 2026-11-05, gitea#201: two
/// writes in a row failed); a few hundred ms are enough. A macro rather than a function
/// taking an async closure: that one broke the `Send` inference of the Tauri commands.
macro_rules! retry_stale {
    ($op:expr) => {{
        let mut attempt = 1;
        loop {
            match $op {
                Err(TidalError::Api { status: 412, .. }) if attempt < STALE_ATTEMPTS => {
                    tracing::debug!("stale ETag, new attempt ({attempt})");
                    tokio::time::sleep(STALE_DELAY).await;
                    attempt += 1;
                }
                other => break other.map_err(stale_to_conflict),
            }
        }
    }};
}

// After the macro: `batch` and `replace` use it.
mod batch;
mod favorites;
pub(super) mod lost;
mod replace;

use lost::{Answer, Failed, answer};

/// ETag reads while waiting for an up-to-date replica (`fresh_version`, `settle`).
const VERSION_ATTEMPTS: usize = 6;
const VERSION_DELAY: std::time::Duration = std::time::Duration::from_millis(250);

/// Tracks sent per add request (the API's `limit`).
const ADD_CHUNK: usize = 100;

impl TidalClient {
    /// The user's playlists, the only ones they can change.
    pub async fn own_playlists(&self) -> Result<Vec<PlaylistSummary>> {
        let mut playlists = self.library_playlists().await?.items;
        playlists.retain(|p| p.mine);
        Ok(playlists)
    }

    /// Creates a playlist at the root of the library and returns its uuid.
    pub async fn create_playlist(&self, title: &str, description: &str) -> Result<String> {
        let query = [
            ("name", title.to_owned()),
            ("description", description.to_owned()),
            ("folderId", "root".to_owned()),
        ];
        let path = "my-collection/playlists/folders/create-playlist";
        let created: RawCreated = self
            .write(Method::PUT, API_V2, path, &query, None, None)
            .await?
            .json()
            .await
            .map_err(|e| super::json_error(path, e))?;
        Ok(created.data.uuid)
    }

    /// Deletes a playlist of the user (gitea#201).
    pub async fn delete_playlist(&self, uuid: &str) -> Result<()> {
        self.playlists.remove(uuid);
        let query = [("trns", format!("trn:playlist:{uuid}"))];
        let path = "my-collection/playlists/folders/remove";
        self.write(Method::PUT, API_V2, path, &query, None, None)
            .await
            .map(drop)
    }

    /// Adds tracks at the end of a playlist, in order, without duplicates.
    /// Returns the number of tracks actually added (0 if they were all there); a failure after
    /// some of them went in says so (`PartlyAdded`).
    pub async fn add_to_playlist(&self, uuid: &str, ids: &[TrackId]) -> Result<usize> {
        // Kept copy cleared before writing: even a partial failure makes it wrong.
        self.playlists.remove(uuid);
        let mut added = 0;
        for chunk in ids.chunks(ADD_CHUNK) {
            added += self
                .add_chunk(uuid, chunk)
                .await
                .map_err(|e| after_adding(added, ids.len(), e))?;
        }
        Ok(added)
    }

    async fn add_chunk(&self, uuid: &str, ids: &[TrackId]) -> Result<usize> {
        let path = format!("playlists/{uuid}/items");
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        let form = [
            ("trackIds", ids.join(",")),
            ("onArtifactNotFound", "FAIL".to_owned()),
            ("onDupes", "SKIP".to_owned()),
        ];
        // Each addition changes the ETag: it is read again before each request.
        let (resp, etag) = retry_stale!(
            async {
                let etag = self.fresh_version(uuid).await?.etag;
                self.write_raw(Method::POST, API_V1, &path, &[], Some(&form), Some(&etag))
                    .await
                    .map(|r| (r, etag))
            }
            .await
        )?;
        self.settle(uuid, &etag).await;
        let resp: RawAdded = resp.json().await.map_err(|e| super::json_error(&path, e))?;
        Ok(resp.added_item_ids.len())
    }

    /// Puts a track back at position `index` (0 = first): undoing a removal (gitea#349).
    /// `onDupes=ADD`: the track comes back even if it is elsewhere in the playlist.
    /// Returns `false` if nothing was added.
    pub async fn insert_in_playlist(&self, uuid: &str, index: usize, id: TrackId) -> Result<bool> {
        Ok(self.send_insertion(uuid, index, id).await?)
    }

    /// Like `insert_in_playlist`, looked up if its answer is lost (#450).
    pub(super) async fn send_insertion(
        &self,
        uuid: &str,
        index: usize,
        id: TrackId,
    ) -> std::result::Result<bool, Failed> {
        self.playlists.remove(uuid);
        let path = format!("playlists/{uuid}/items");
        let form = [
            ("trackIds", id.to_string()),
            ("onArtifactNotFound", "FAIL".to_owned()),
            ("onDupes", "ADD".to_owned()),
            ("toIndex", index.to_string()),
        ];
        let (sent, version) = retry_stale!(
            async {
                let version = self.fresh_version(uuid).await?;
                let etag = Some(version.etag.as_str());
                let sent = self
                    .write_raw(Method::POST, API_V1, &path, &[], Some(&form), etag)
                    .await;
                answer(sent).map(|sent| (sent, version))
            }
            .await
        )?;
        let cause = match sent {
            Answer::Received(resp) => {
                self.settle(uuid, &version.etag).await;
                match resp.json::<RawAdded>().await {
                    Ok(added) => return Ok(!added.added_item_ids.is_empty()),
                    // Accepted, without knowing whether the track was added.
                    Err(e) => super::json_error(&path, e),
                }
            }
            Answer::Lost(cause) => cause,
        };
        let op = ListOp::Insert {
            index,
            track_id: id,
        };
        self.look_up(uuid, &[op], version, cause).await?;
        Ok(true)
    }

    /// Removes the track at this position (0 = first), after checking that it is indeed
    /// `expected`: the playlist may have changed elsewhere since it was shown.
    pub async fn remove_from_playlist(
        &self,
        uuid: &str,
        index: usize,
        expected: TrackId,
    ) -> Result<()> {
        Ok(self.send_removal(uuid, &[(index, expected)]).await?)
    }

    /// Moves track `from` so that it ends up at position `to` (gitea#201): POST v1
    /// `playlists/{uuid}/items/{from}` with `toIndex` **in the form** (in the query, it is
    /// ignored without an error). Past the end, the track goes to the end.
    pub async fn move_in_playlist(
        &self,
        uuid: &str,
        from: usize,
        to: usize,
        expected: TrackId,
    ) -> Result<()> {
        let path = format!("playlists/{uuid}/items/{from}");
        let form = [("toIndex", to.to_string())];
        let etag = retry_stale!(
            async {
                let etag = self.checked_version(uuid, &[(from, expected)]).await?.etag;
                self.write_raw(Method::POST, API_V1, &path, &[], Some(&form), Some(&etag))
                    .await
                    .map(|_| etag)
            }
            .await
        )?;
        self.settle(uuid, &etag).await;
        Ok(())
    }

    /// Renames and changes the description (gitea#201): POST v1 `playlists/{uuid}` (form `title`,
    /// `description`), visible at once.
    pub async fn edit_playlist(&self, uuid: &str, title: &str, description: &str) -> Result<()> {
        self.playlists.remove(uuid);
        let path = format!("playlists/{uuid}");
        let form = [
            ("title", title.to_owned()),
            ("description", description.to_owned()),
        ];
        let etag = retry_stale!(
            async {
                let etag = self.fresh_version(uuid).await?.etag;
                self.write_raw(Method::POST, API_V1, &path, &[], Some(&form), Some(&etag))
                    .await
                    .map(|_| etag)
            }
            .await
        )?;
        self.settle(uuid, &etag).await;
        Ok(())
    }

    /// Version whose ETag goes with a change: never older than the last version seen after one of the
    /// app's writes (`versions.rs`); a replica lagging behind is read again.
    async fn fresh_version(&self, uuid: &str) -> Result<ListVersion> {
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
    async fn settle(&self, uuid: &str, before: &str) {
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
    pub(super) async fn playlist_version(&self, uuid: &str) -> Result<ListVersion> {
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

    /// Write; a refused ETag (412) becomes `TidalError::Conflict`.
    pub(super) async fn write(
        &self,
        method: Method,
        base: &str,
        path: &str,
        query: &[(&str, String)],
        form: Option<&[(&str, String)]>,
        if_none_match: Option<&str>,
    ) -> Result<reqwest::Response> {
        self.write_raw(method, base, path, query, form, if_none_match)
            .await
            .map_err(stale_to_conflict)
    }

    /// Write that lets the 412 through, for `retry_stale`.
    async fn write_raw(
        &self,
        method: Method,
        base: &str,
        path: &str,
        query: &[(&str, String)],
        form: Option<&[(&str, String)]>,
        if_none_match: Option<&str>,
    ) -> Result<reqwest::Response> {
        self.call(&Call {
            method,
            base,
            path,
            query,
            form,
            json: None,
            if_none_match,
            headers: &[],
        })
        .await
    }
}

/// Failure of an addition of `total` tracks once `added` of them went in.
fn after_adding(added: usize, total: usize, cause: TidalError) -> TidalError {
    if added == 0 {
        return cause;
    }
    TidalError::PartlyAdded {
        added,
        total,
        cause: Box::new(cause),
    }
}

/// The tracks are no longer where they were read.
fn playlist_changed() -> TidalError {
    TidalError::Conflict(
        crate::i18n::tr(
            "la playlist a changé, rouvrez-la avant de la modifier",
            "the playlist has changed, reopen it before editing it",
        )
        .into(),
    )
}

fn stale_to_conflict(e: TidalError) -> TidalError {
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

#[derive(Deserialize)]
struct RawCreated {
    data: RawCreatedPlaylist,
}

#[derive(Deserialize)]
struct RawCreatedPlaylist {
    uuid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAdded {
    #[serde(default)]
    added_item_ids: Vec<u64>,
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

#[derive(Deserialize)]
struct RawItem {
    item: RawItemId,
}

#[derive(Deserialize)]
struct RawItemId {
    id: TrackId,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_halfway_says_how_many_tracks_went_in() {
        let failure = || TidalError::Conflict("changed elsewhere".into());
        assert!(matches!(
            after_adding(0, 250, failure()),
            TidalError::Conflict(_)
        ));
        let message = after_adding(100, 250, failure()).to_string();
        for part in ["100", "250", "changed elsewhere"] {
            assert!(message.contains(part), "{message}");
        }
    }

    #[test]
    fn added_ids_empty_on_duplicate() {
        let raw: RawAdded =
            serde_json::from_str(r#"{"lastUpdated":1793366927853,"addedItemIds":[]}"#).unwrap();
        assert!(raw.added_item_ids.is_empty());
        let raw: RawAdded =
            serde_json::from_str(r#"{"lastUpdated":1,"addedItemIds":[156749594,156749595]}"#)
                .unwrap();
        assert_eq!(raw.added_item_ids.len(), 2);
    }
}
