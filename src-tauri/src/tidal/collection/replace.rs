//! "Replace" of a clean-up (gitea#382): the new track goes in at the position of the old one,
//! which is then removed. Two requests: when the second one fails, the playlist is read again
//! before anything is undone. An answer can be lost while the removal went through, and taking
//! the new track back would then lose both (#427).

use reqwest::Method;

use super::super::api::API_V1;
use super::super::cleanup::ops;
use super::super::models::{ListOp, TrackId};
use super::super::{TidalClient, TidalError};
use super::lost::{Answer, Failed, Left, Stopped, answer};
// `retry_stale!` uses the last three.
use super::{STALE_ATTEMPTS, STALE_DELAY, stale_to_conflict};

/// A replacement, and the changes it is made of.
#[derive(Debug, Clone, Copy)]
struct Replacement {
    index: usize,
    old: TrackId,
    new: TrackId,
}

/// How far a replacement went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Only the old track is there.
    Before,
    /// Both are, the new one first.
    Both,
    /// Only the new one is.
    Done,
}

impl Replacement {
    fn whole(self) -> ListOp {
        ListOp::Replace {
            index: self.index,
            track_id: self.old,
            with: self.new,
        }
    }

    fn insertion(self) -> ListOp {
        ListOp::Insert {
            index: self.index,
            track_id: self.new,
        }
    }

    /// The old track, just after the new one.
    fn removal(self) -> ListOp {
        ListOp::Remove {
            index: self.index.saturating_add(1),
            track_id: self.old,
        }
    }

    fn taking_back(self) -> ListOp {
        ops::inverse(self.insertion())
    }

    fn left(self, stage: Stage) -> Left {
        let (undo, rest) = match stage {
            Stage::Before => (None, Some(self.whole())),
            Stage::Both => (Some(self.taking_back()), Some(self.removal())),
            // Whole, so that an old track that cannot come back leaves the new one there.
            Stage::Done => (Some(ops::inverse(self.whole())), None),
        };
        Left {
            undo: undo.into_iter().collect(),
            rest: rest.into_iter().collect(),
        }
    }

    /// Stopped by the outcome of `sent`, which leads to the stage `made`, or leaves it at `not`.
    fn stopped(self, failed: Failed, sent: ListOp, made: Stage, not: Stage) -> Stopped {
        Stopped::new(failed, vec![sent], self.left(made), self.left(not))
    }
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
    ) -> std::result::Result<bool, Stopped> {
        let change = Replacement {
            index,
            old: track_id,
            new: with,
        };
        let old = index.checked_add(1).ok_or_else(|| {
            let error = TidalError::Conflict(
                crate::i18n::tr(
                    "position trop grande dans la playlist",
                    "playlist position too large",
                )
                .into(),
            );
            Stopped::at(error, change.left(Stage::Before))
        })?;
        // The new track first: a failure never loses the old one.
        match self.insert_checked(uuid, index, with).await {
            Ok(true) => {}
            Ok(false) => return Ok(false),
            Err(failed) => {
                return Err(change.stopped(failed, change.insertion(), Stage::Both, Stage::Before));
            }
        }
        let error = match self.send_removal(uuid, &[(old, track_id)]).await {
            Ok(()) => return Ok(true),
            Err(Failed::NotMade(error)) => error,
            // The old track may be gone: the new one stays (#427).
            Err(failed) => {
                return Err(change.stopped(failed, change.removal(), Stage::Done, Stage::Both));
            }
        };
        let refused = matches!(error, TidalError::Conflict(_));
        // Time for the replicas to know about what was just written.
        tokio::time::sleep(STALE_DELAY).await;
        match self.settle_replace(uuid, change, refused).await {
            Ok(After::Done) => {
                tracing::info!("replacement done all the same: {error}");
                Ok(true)
            }
            Ok(After::TakeBack) => Err(Stopped::at(error, change.left(Stage::Before))),
            Ok(After::LeaveAlone) => {
                tracing::warn!(
                    "playlist changed during a replacement, new track left in it: {error}"
                );
                Err(Stopped::changed())
            }
            // What to tell the user: nothing can go on from there.
            Err(Failed::Changed) => {
                tracing::warn!("playlist changed while a replacement was taken back: {error}");
                Err(Stopped::changed())
            }
            Err(failed) => {
                tracing::warn!("new track not taken back after a replacement: {failed:?}");
                let mut stopped =
                    change.stopped(failed, change.taking_back(), Stage::Before, Stage::Both);
                // What stopped the replacement in the first place.
                stopped.error = error;
                Err(stopped)
            }
        }
    }

    /// Reads both positions again and takes the new track back if the old one is still there,
    /// under the version that was read.
    async fn settle_replace(
        &self,
        uuid: &str,
        change: Replacement,
        refused: bool,
    ) -> std::result::Result<After, Failed> {
        let index = change.index;
        let path = format!("playlists/{uuid}/items/{index}");
        let (after, sent, version) = retry_stale!(
            async {
                let (version, now) = self.version_and_tracks(uuid, index, index + 1).await?;
                let after = after_failed_removal(&now, change.new, change.old, refused);
                let sent = if after == After::TakeBack {
                    let etag = Some(version.etag.as_str());
                    let sent = self
                        .write_raw(Method::DELETE, API_V1, &path, &[], None, etag)
                        .await;
                    Some(answer(sent)?)
                } else {
                    None
                };
                Ok((after, sent, version))
            }
            .await
        )?;
        match sent {
            Some(Answer::Received(_)) => self.settle(uuid, &version.etag).await,
            Some(Answer::Lost(cause)) => {
                self.look_up(uuid, &[change.taking_back()], version, cause)
                    .await?;
            }
            None => {}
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
