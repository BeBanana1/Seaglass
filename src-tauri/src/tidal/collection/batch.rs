//! Batch writes for the multiple selection (gitea#332), checked by
//! `cargo test live_batch -- --ignored --nocapture`.
//!
//! - Favorites: POST v1 `users/{id}/favorites/tracks` accepts several comma-separated
//!   `trackIds`; DELETE `…/favorites/tracks/{a,b,c}` removes several tracks at once.
//! - Playlist: DELETE v1 `playlists/{uuid}/items/{i,j,k}` removes several positions in one
//!   request (a single version of the playlist, so a single ETag).

use reqwest::Method;

use super::super::api::API_V1;
use super::super::cleanup::ops;
use super::super::models::{LikeTarget, ListOp, ListOpsResult, ListPlan, ListVersion, TrackId};
use super::super::paging::try_join_bounded;
use super::super::raw::RawPage;
use super::super::{Result, TidalClient, TidalError};
use super::lost::{Answer, Failed, Stopped, answer};
// `retry_stale!` uses `TidalError` and the last three.
use super::{RawItem, STALE_ATTEMPTS, STALE_DELAY, playlist_changed, stale_to_conflict};

/// Tracks per request (favorites, removed positions): the id ends up in the path or
/// the form, so we stay far from URL limits.
const CHUNK: usize = 100;
/// Tracks read per page to check positions before a removal.
const PAGE: usize = 100;
/// Of these pages, how many are read at once.
const PARALLEL: usize = 4;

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
            self.checked_version(uuid, &items).await?;
        }
        // From bottom to top, in batches: a removed batch does not shift the positions of the
        // following batches, higher up in the playlist.
        let mut left = items.len();
        for chunk in items.rchunks(CHUNK) {
            let failed = match self.send_removal(uuid, chunk).await {
                Ok(()) => {
                    left -= chunk.len();
                    continue;
                }
                Err(failed) => failed,
            };
            // Nothing removed, for sure.
            if left == items.len() && !matches!(failed, Failed::Unsure { .. }) {
                return Err(failed.into());
            }
            return Ok(stopped_removal(&items, left, chunk.len(), failed));
        }
        Ok(ListOpsResult {
            applied: items.len(),
            undo: ListPlan::of(ops::undo(&removals(&items))),
            ..Default::default()
        })
    }

    /// Removes in one request the tracks at these positions (sorted), after checking them; looked
    /// up if its answer is lost (#450).
    pub(in crate::tidal) async fn send_removal(
        &self,
        uuid: &str,
        items: &[(usize, TrackId)],
    ) -> std::result::Result<(), Failed> {
        let indices: Vec<String> = items.iter().map(|(i, _)| i.to_string()).collect();
        let path = format!("playlists/{uuid}/items/{}", indices.join(","));
        let (sent, version) = retry_stale!(
            async {
                let version = self.checked_version(uuid, items).await?;
                let etag = Some(version.etag.as_str());
                let sent = self
                    .write_raw(Method::DELETE, API_V1, &path, &[], None, etag)
                    .await;
                answer(sent).map(|sent| (sent, version))
            }
            .await
        )?;
        match sent {
            Answer::Received(_) => {
                self.settle(uuid, &version.etag).await;
                Ok(())
            }
            Answer::Lost(cause) => self.look_up(uuid, &removals(items), version, cause).await,
        }
    }

    /// Kept copy cleared, then the playlist's version and its tracks from position `first` to
    /// `last` at least (fewer if the playlist ends before). Version read first: a change between
    /// the two gives a 412.
    pub(super) async fn version_and_tracks(
        &self,
        uuid: &str,
        first: usize,
        last: usize,
    ) -> Result<(ListVersion, Vec<TrackId>)> {
        self.playlists.remove(uuid);
        let version = self.fresh_version(uuid).await?;
        let found = self.tracks_between(uuid, first, last).await?;
        Ok((version, found))
    }

    /// Tracks from position `first` to `last`, read in pages; fewer if the playlist ends before.
    async fn tracks_between(&self, uuid: &str, first: usize, last: usize) -> Result<Vec<TrackId>> {
        let path = format!("playlists/{uuid}/items");
        let mut found: Vec<TrackId> = Vec::new();
        let mut offset = first;
        while offset <= last {
            let limit = PAGE.min(last - offset + 1);
            let query = [("offset", offset.to_string()), ("limit", limit.to_string())];
            let page: RawPage<RawItem> = self.get(&path, &query).await?;
            if page.items.is_empty() {
                break;
            }
            offset += page.items.len();
            found.extend(page.items.into_iter().map(|i| i.item.id));
        }
        Ok(found)
    }

    /// Kept copy cleared, then the playlist's version, after checking that each track is indeed at
    /// its position (sorted). Only what is around these positions is read (#456).
    pub(super) async fn checked_version(
        &self,
        uuid: &str,
        items: &[(usize, TrackId)],
    ) -> Result<ListVersion> {
        self.playlists.remove(uuid);
        let version = self.fresh_version(uuid).await?;
        // Futures built in a loop (see `paging.rs`: inference of `Send`).
        let mut checks = Vec::new();
        for group in groups(items) {
            checks.push(async move {
                let (Some(first), Some(last)) = (group.first(), group.last()) else {
                    return Ok(());
                };
                let found = self.tracks_between(uuid, first.0, last.0).await?;
                let at = |index: usize| found.get(index - first.0).copied();
                if group.iter().any(|(index, id)| at(*index) != Some(*id)) {
                    return Err(playlist_changed());
                }
                Ok(())
            });
        }
        try_join_bounded(checks, PARALLEL).await?;
        Ok(version)
    }
}

/// Splits positions (sorted) into groups that fit in one page each.
fn groups(items: &[(usize, TrackId)]) -> impl Iterator<Item = &[(usize, TrackId)]> {
    let mut left = items;
    std::iter::from_fn(move || {
        let start = left.first()?.0;
        let fits = left.partition_point(|(index, _)| index - start < PAGE);
        let (group, rest) = left.split_at(fits);
        left = rest;
        Some(group)
    })
}

/// Removal of `items` (sorted by position), from the last to the first. Undone from the first to
/// the last: each track put back restores the positions of the following ones.
fn removals(items: &[(usize, TrackId)]) -> Vec<ListOp> {
    items
        .iter()
        .rev()
        .map(|&(index, track_id)| ListOp::Remove { index, track_id })
        .collect()
}

/// Result of a removal of `items` (sorted by position) from the last to the first, stopped with
/// `left` of them still there, or `left - batch`: `failed` is the outcome of the last batch sent.
fn stopped_removal(
    items: &[(usize, TrackId)],
    left: usize,
    batch: usize,
    failed: Failed,
) -> ListOpsResult {
    let (left, removed) = items.split_at(left);
    let (rest, sent) = left.split_at(left.len().saturating_sub(batch));
    Stopped::single(failed, removals(sent)).result(
        removed.len(),
        0,
        ops::undo(&removals(removed)),
        removals(rest),
    )
}

fn join(ids: &[TrackId]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::super::lost::resolved;
    use super::*;

    fn insert(index: usize, id: u64) -> ListOp {
        ListOp::Insert {
            index,
            track_id: TrackId(id),
        }
    }

    fn remove(index: usize, id: u64) -> ListOp {
        ListOp::Remove {
            index,
            track_id: TrackId(id),
        }
    }

    fn picked() -> Vec<(usize, TrackId)> {
        [(2, 12), (5, 15), (7, 17), (9, 19)]
            .map(|(index, id)| (index, TrackId(id)))
            .to_vec()
    }

    #[test]
    fn far_positions_are_checked_apart() {
        let positions = |of: &[usize]| -> Vec<(usize, TrackId)> {
            of.iter().map(|&i| (i, TrackId(i as u64))).collect()
        };
        let split = |of: &[usize]| -> Vec<Vec<usize>> {
            groups(&positions(of))
                .map(|g| g.iter().map(|(i, _)| *i).collect())
                .collect()
        };
        assert!(split(&[]).is_empty());
        assert_eq!(split(&[7]), [[7]]);
        // The first page starts at the first position, not at a multiple of its size.
        assert_eq!(split(&[50, 149, 150]), [vec![50, 149], vec![150]]);
        assert_eq!(
            split(&[0, 3, 5_000, 9_999]),
            [vec![0, 3], vec![5_000], vec![9_999]]
        );
        let side_by_side: Vec<usize> = (0..250).collect();
        let sizes: Vec<usize> = split(&side_by_side).iter().map(Vec::len).collect();
        assert_eq!(sizes, [100, 100, 50]);
    }

    #[test]
    fn a_removal_is_undone_from_the_first_position() {
        let undo = ops::undo(&removals(&picked()));
        assert_eq!(
            undo,
            [insert(2, 12), insert(5, 15), insert(7, 17), insert(9, 19)]
        );
    }

    #[test]
    fn a_removal_stopped_halfway_gives_what_was_removed() {
        // The first batch, at the end of the playlist, went through.
        let failed = Failed::NotMade(TidalError::Decode("offline".into()));
        let half = stopped_removal(&picked(), 2, 1, failed);
        assert_eq!(half.applied, 2);
        assert_eq!(half.undo, ListPlan::of(vec![insert(7, 17), insert(9, 19)]));
        assert_eq!(half.rest, ListPlan::of(vec![remove(5, 15), remove(2, 12)]));
        assert!(half.error.unwrap().contains("offline"));
    }

    /// The tracks of a batch whose answer was lost come back with the others if they were
    /// removed, at positions that hold in both cases (#450).
    #[test]
    fn a_batch_in_doubt_is_part_of_the_undo() {
        let unsure = || Failed::Unsure {
            version: ListVersion {
                etag: "\"1\"".into(),
                count: Some(10),
            },
            cause: TidalError::Decode("cut".into()),
        };
        let half = stopped_removal(&picked(), 3, 2, unsure());
        assert_eq!(half.applied, 1);
        let undo = half.undo.unwrap();
        let doubt = undo.unsure.unwrap();
        assert_eq!(doubt.sent, [remove(7, 17), remove(5, 15)]);
        let made = resolved(doubt.clone(), undo.ops.clone(), true).0;
        assert_eq!(made, [insert(5, 15), insert(7, 17), insert(9, 19)]);
        assert_eq!(resolved(doubt, undo.ops, false).0, [insert(9, 19)]);
        // Gone on with, both of its tracks count.
        let rest = half.rest.unwrap();
        let made = resolved(rest.unsure.unwrap(), rest.ops, true);
        assert_eq!(made, (vec![remove(2, 12)], 2));

        // The first and only batch: something to undo all the same.
        let only = stopped_removal(&picked(), 4, 4, unsure());
        assert_eq!(only.applied, 0);
        assert_eq!(only.undo.unwrap().unsure.unwrap().if_made.len(), 4);
    }
}
