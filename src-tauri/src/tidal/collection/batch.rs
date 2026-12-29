//! Batch writes for the multiple selection (gitea#332), checked by
//! `cargo test live_batch -- --ignored --nocapture`.
//!
//! - Favorites: POST v1 `users/{id}/favorites/tracks` accepts several comma-separated
//!   `trackIds`; DELETE `…/favorites/tracks/{a,b,c}` removes several tracks at once.
//! - Playlist: DELETE v1 `playlists/{uuid}/items/{i,j,k}` removes several positions in one
//!   request (a single version of the playlist, so a single ETag).

use reqwest::Method;

use super::super::api::API_V1;
use super::super::models::{LikeTarget, ListOp, ListOpsResult, TrackId};
use super::super::raw::RawPage;
use super::super::{Result, TidalClient, TidalError};
// `retry_stale!` uses the last three.
use super::{RawItem, STALE_ATTEMPTS, STALE_DELAY, stale_to_conflict};

/// Tracks per request (favorites, removed positions): the id ends up in the path or
/// the form, so we stay far from URL limits.
const CHUNK: usize = 100;
/// Tracks read per page to check positions before a removal.
const PAGE: usize = 100;

impl TidalClient {
    /// Adds or removes several tracks from the favorites. Tracks already in the requested
    /// state are ignored by the caller; here everything is sent.
    pub async fn set_tracks_liked(&self, ids: &[TrackId], liked: bool) -> Result<()> {
        let since = self.account_mark();
        let user = self.user_id().await?;
        for chunk in ids.chunks(CHUNK) {
            let joined = join(chunk);
            if liked {
                let form = [
                    ("trackIds", joined),
                    ("onArtifactNotFound", "FAIL".to_owned()),
                ];
                let path = format!("users/{user}/favorites/tracks");
                self.write(Method::POST, API_V1, &path, &[], Some(&form), None)
                    .await?;
            } else {
                let path = format!("users/{user}/favorites/tracks/{joined}");
                self.write(Method::DELETE, API_V1, &path, &[], None, None)
                    .await?;
            }
            self.for_account(since, || {
                for id in chunk {
                    self.likes.set(&LikeTarget::Track { id: *id }, liked);
                }
            })
            .await;
        }
        Ok(())
    }

    /// Removes several tracks from a playlist, designated by their position (0 = first) and
    /// the track expected at that position: everything is refused if one of them has changed.
    /// A failure after a first batch gives what was removed, so that it can be undone (#402).
    pub async fn remove_many_from_playlist(
        &self,
        uuid: &str,
        items: &[(usize, TrackId)],
    ) -> Result<ListOpsResult> {
        let mut items = items.to_vec();
        items.sort_unstable_by_key(|(index, _)| *index);
        items.dedup_by_key(|(index, _)| *index);
        // Each batch checks its own positions: with several of them, all are checked before
        // the first removal.
        if items.len() > CHUNK {
            self.checked_etag_many(uuid, &items).await?;
        }
        // From bottom to top, in batches: a removed batch does not shift the positions of the
        // following batches, higher up in the playlist.
        let mut left = items.len();
        for chunk in items.rchunks(CHUNK) {
            match self.remove_chunk(uuid, chunk).await {
                Ok(()) => left -= chunk.len(),
                Err(e) if left == items.len() => return Err(e),
                Err(e) => return Ok(removal(&items, left, Some(e.to_string()))),
            }
        }
        Ok(removal(&items, 0, None))
    }

    async fn remove_chunk(&self, uuid: &str, chunk: &[(usize, TrackId)]) -> Result<()> {
        let indices: Vec<String> = chunk.iter().map(|(i, _)| i.to_string()).collect();
        let path = format!("playlists/{uuid}/items/{}", indices.join(","));
        let etag = retry_stale!(
            async {
                let etag = self.checked_etag_many(uuid, chunk).await?;
                self.write_raw(Method::DELETE, API_V1, &path, &[], None, Some(&etag))
                    .await
                    .map(|_| etag)
            }
            .await
        )?;
        self.settle(uuid, &etag).await;
        Ok(())
    }

    /// Kept copy cleared, then the playlist's ETag and its tracks from position `first` to
    /// `last` at least, read in pages (fewer if the playlist ends before). ETag read first: a
    /// change between the two gives a 412.
    pub(super) async fn etag_and_tracks(
        &self,
        uuid: &str,
        first: usize,
        last: usize,
    ) -> Result<(String, Vec<TrackId>)> {
        self.playlists.remove(uuid);
        let etag = self.fresh_etag(uuid).await?;
        let path = format!("playlists/{uuid}/items");
        let mut found: Vec<TrackId> = Vec::new();
        let mut offset = first;
        while offset <= last {
            let query = [("offset", offset.to_string()), ("limit", PAGE.to_string())];
            let page: RawPage<RawItem> = self.get(&path, &query).await?;
            if page.items.is_empty() {
                break;
            }
            offset += page.items.len();
            found.extend(page.items.into_iter().map(|i| i.item.id));
        }
        Ok((etag, found))
    }

    /// Like `checked_etag`, for several sorted positions (at least one).
    async fn checked_etag_many(&self, uuid: &str, items: &[(usize, TrackId)]) -> Result<String> {
        let (Some(first), Some(last)) = (items.first(), items.last()) else {
            return self.fresh_etag(uuid).await;
        };
        let (etag, found) = self.etag_and_tracks(uuid, first.0, last.0).await?;
        let at = |index: usize| found.get(index - first.0).copied();
        if items.iter().any(|(index, id)| at(*index) != Some(*id)) {
            return Err(TidalError::Conflict(
                crate::i18n::tr(
                    "la playlist a changé, rouvrez-la avant de la modifier",
                    "the playlist has changed, reopen it before editing it",
                )
                .into(),
            ));
        }
        Ok(etag)
    }
}

/// Result of a removal of `items` (sorted by position) from the last to the first, stopped with
/// `left` of them still there. The undo goes from the smallest position to the largest: each
/// track put back restores the positions of the following ones.
fn removal(items: &[(usize, TrackId)], left: usize, error: Option<String>) -> ListOpsResult {
    let (left, removed) = items.split_at(left);
    ListOpsResult {
        applied: removed.len(),
        skipped: 0,
        undo: removed
            .iter()
            .map(|&(index, track_id)| ListOp::Insert { index, track_id })
            .collect(),
        rest: left
            .iter()
            .rev()
            .map(|&(index, track_id)| ListOp::Remove { index, track_id })
            .collect(),
        error,
    }
}

fn join(ids: &[TrackId]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removal_stopped_halfway_gives_what_was_removed() {
        let items: Vec<(usize, TrackId)> = [(2, 12), (5, 15), (7, 17), (9, 19)]
            .map(|(index, id)| (index, TrackId(id)))
            .to_vec();
        let insert = |index, id| ListOp::Insert {
            index,
            track_id: TrackId(id),
        };
        let remove = |index, id| ListOp::Remove {
            index,
            track_id: TrackId(id),
        };
        let whole = removal(&items, 0, None);
        assert_eq!((whole.applied, whole.error), (4, None));
        assert_eq!(whole.undo[0], insert(2, 12), "from the first position");
        assert!(whole.rest.is_empty());

        // The first batch, at the end of the playlist, went through.
        let half = removal(&items, 2, Some("offline".into()));
        assert_eq!(half.applied, 2);
        assert_eq!(half.undo, [insert(7, 17), insert(9, 19)]);
        assert_eq!(half.rest, [remove(5, 15), remove(2, 12)]);
        assert_eq!(half.error.as_deref(), Some("offline"));
    }
}
