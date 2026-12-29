//! "Replace" of a clean-up (gitea#382): the new track goes in at the position of the old one,
//! which is then removed. Two requests: when the second one fails, the playlist is read again
//! before anything is undone. An answer can be lost while the removal went through, and taking
//! the new track back would then lose both (#427).

use reqwest::Method;

use super::super::api::API_V1;
use super::super::models::{ListOp, TrackId};
use super::super::{Result, TidalClient, TidalError};
// `retry_stale!` uses the last three.
use super::{STALE_ATTEMPTS, STALE_DELAY, stale_to_conflict};

/// Operation stopped by an error, with what is left to do to finish it.
pub struct Unfinished {
    pub error: TidalError,
    pub rest: ListOp,
}

/// What to do once the old track could not be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum After {
    /// The new track is taken back: the playlist is as before.
    TakeBack,
    /// The old track is gone: the replacement went through.
    Done,
    /// Not the expected list: nothing more is touched.
    LeaveAlone,
}

/// `now`: the tracks read at the position of the new track and just after it. `refused`: the
/// removal was refused, so it is not what made the old track disappear.
fn after_failed_removal(now: &[TrackId], new: TrackId, old: TrackId, refused: bool) -> After {
    if now.first() != Some(&new) {
        After::LeaveAlone
    } else if now.get(1) == Some(&old) || refused {
        After::TakeBack
    } else {
        After::Done
    }
}

impl TidalClient {
    /// `track_id`, at `index`, gives its place to `with`. `false`: `with` is refused by the
    /// service, nothing changed.
    pub(in crate::tidal) async fn replace_in_playlist(
        &self,
        uuid: &str,
        index: usize,
        track_id: TrackId,
        with: TrackId,
    ) -> std::result::Result<bool, Unfinished> {
        let whole = |error| Unfinished {
            error,
            rest: ListOp::Replace {
                index,
                track_id,
                with,
            },
        };
        let old = index.checked_add(1).ok_or_else(|| {
            whole(TidalError::Conflict(
                crate::i18n::tr(
                    "position trop grande dans la playlist",
                    "playlist position too large",
                )
                .into(),
            ))
        })?;
        // The new track first: a failure never loses the old one.
        if !self
            .insert_checked(uuid, index, with)
            .await
            .map_err(whole)?
        {
            return Ok(false);
        }
        let Err(error) = self.remove_from_playlist(uuid, old, track_id).await else {
            return Ok(true);
        };
        let refused = matches!(error, TidalError::Conflict(_));
        // Time for the replicas to know about a removal whose answer was lost.
        tokio::time::sleep(STALE_DELAY).await;
        match self
            .settle_replace(uuid, index, track_id, with, refused)
            .await
        {
            Ok(After::Done) => {
                tracing::info!("replacement done, its answer was lost: {error}");
                Ok(true)
            }
            Ok(After::TakeBack) => Err(whole(error)),
            Ok(After::LeaveAlone) => {
                tracing::warn!("playlist changed during a replacement, new track left in it");
                Err(whole(error))
            }
            Err(e) => {
                tracing::warn!("playlist unreadable after a replacement, both tracks left: {e}");
                Err(Unfinished {
                    error,
                    rest: ListOp::Remove {
                        index: old,
                        track_id,
                    },
                })
            }
        }
    }

    /// Reads both positions again and takes the new track back if the old one is still there,
    /// under the version that was read.
    async fn settle_replace(
        &self,
        uuid: &str,
        index: usize,
        old: TrackId,
        new: TrackId,
        refused: bool,
    ) -> Result<After> {
        let path = format!("playlists/{uuid}/items/{index}");
        let (after, etag) = retry_stale!(
            async {
                let (etag, now) = self.etag_and_tracks(uuid, index, index + 1).await?;
                let after = after_failed_removal(&now, new, old, refused);
                if after == After::TakeBack {
                    self.write_raw(Method::DELETE, API_V1, &path, &[], None, Some(&etag))
                        .await?;
                }
                Ok((after, etag))
            }
            .await
        )?;
        if after == After::TakeBack {
            self.settle(uuid, &etag).await;
        }
        Ok(after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: TrackId = TrackId(1);
    const OLD: TrackId = TrackId(2);
    const OTHER: TrackId = TrackId(3);

    #[test]
    fn the_new_track_is_only_taken_back_when_the_old_one_is_there() {
        let after = |now: &[TrackId]| after_failed_removal(now, NEW, OLD, false);
        assert_eq!(after(&[NEW, OLD]), After::TakeBack);
        // The removal went through and its answer was lost: both would be gone (#427).
        assert_eq!(after(&[NEW, OTHER]), After::Done);
        assert_eq!(after(&[NEW]), After::Done, "last track of the playlist");
    }

    #[test]
    fn an_unexpected_list_is_left_alone() {
        for now in [&[OLD, OTHER][..], &[OTHER, NEW], &[]] {
            for refused in [false, true] {
                let after = after_failed_removal(now, NEW, OLD, refused);
                assert_eq!(after, After::LeaveAlone, "{now:?}");
            }
        }
    }

    #[test]
    fn a_refused_removal_did_not_go_through() {
        // Old track moved or removed elsewhere: the replacement did not happen.
        let after = after_failed_removal(&[NEW, OTHER], NEW, OLD, true);
        assert_eq!(after, After::TakeBack);
    }
}
