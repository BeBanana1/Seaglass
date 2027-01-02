//! Playlist changes whose answer was lost (#450): a timeout or a cut between the request and its
//! answer says nothing about what TIDAL did. The playlist is read again and tells: the version
//! (ETag) moves with every change, and the number of tracks and the ones at the positions
//! concerned say whose it was.
//!
//! When it cannot be read either, the doubt goes to the UI with the operations left
//! ([`Unsure`]): "Continue" and "Undo" look it up before anything else.

use reqwest::Response;

use super::super::cleanup::ops;
use super::super::models::{ListOp, ListOpsResult, ListPlan, ListVersion, TrackId, Unsure};
use super::super::versions::{self, ATTEMPTS as VERSION_ATTEMPTS, DELAY as VERSION_DELAY};
use super::super::{Result, TidalClient, TidalError};
use super::etag::STALE_DELAY;
use super::playlist_changed;

/// Why a playlist change did not go through, as far as is known.
#[derive(Debug)]
pub enum Failed {
    /// Nothing changed.
    NotMade(TidalError),
    /// Sent for `version`, its answer lost to `cause`, and the playlist could not be read again:
    /// made or not.
    Unsure {
        version: ListVersion,
        cause: TidalError,
    },
    /// Same, and the playlist read again is neither the one before the change nor the one after:
    /// it changed elsewhere too, the positions no longer hold.
    Changed,
}

impl From<TidalError> for Failed {
    fn from(e: TidalError) -> Self {
        Self::NotMade(e)
    }
}

impl From<Failed> for TidalError {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::NotMade(e) | Failed::Unsure { cause: e, .. } => e,
            Failed::Changed => playlist_changed(),
        }
    }
}

/// What came back from a change.
pub(super) enum Answer {
    Received(Response),
    /// Nothing that says whether it was made.
    Lost(TidalError),
}

/// Sorts the outcome of a write: only the errors that say it was not made stay errors.
pub(super) fn answer(sent: Result<Response>) -> Result<Answer> {
    match sent {
        Ok(response) => Ok(Answer::Received(response)),
        Err(e) if e.leaves_doubt() => Ok(Answer::Lost(e)),
        Err(e) => Err(e),
    }
}

/// What became of a change whose answer was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Made,
    NotMade,
    /// See [`Failed::Changed`].
    Changed,
}

/// `before`: the playlist `sent` was for. `at`: its track at a position `now`.
fn fate_of(
    sent: &[ListOp],
    before: &ListVersion,
    now: &ListVersion,
    at: impl Fn(usize) -> Option<TrackId>,
) -> Fate {
    if !versions::is_newer(&now.etag, &before.etag) {
        return Fate::NotMade;
    }
    let removal = matches!(sent.first(), Some(ListOp::Remove { .. }));
    // Whether the number of tracks is the one `sent` leads to.
    let expected = before.count.zip(now.count).map(|(before, now)| {
        let sent = u32::try_from(sent.len()).unwrap_or(u32::MAX);
        let after = if removal {
            before.checked_sub(sent)
        } else {
            before.checked_add(sent)
        };
        after == Some(now)
    });
    let there = |op: &ListOp| match *op {
        ListOp::Insert { index, track_id }
        | ListOp::Remove { index, track_id }
        | ListOp::Replace {
            index,
            with: track_id,
            ..
        } => at(index) == Some(track_id),
    };
    let made = match expected {
        // The tracks that follow come up in the place of the removed ones, and may be the same:
        // only their number tells.
        Some(expected) if removal => expected,
        // The same track may have been there already.
        Some(expected) => expected && sent.iter().all(there),
        None if removal => !sent.iter().all(there),
        None => sent.iter().all(there),
    };
    if made { Fate::Made } else { Fate::Changed }
}

impl TidalClient {
    /// `Ok` if `sent`, a single request made for `version`, went through although its answer was
    /// lost to `cause`.
    pub(super) async fn look_up(
        &self,
        uuid: &str,
        sent: &[ListOp],
        version: ListVersion,
        cause: TidalError,
    ) -> std::result::Result<(), Failed> {
        // Time for the replicas to know about it.
        tokio::time::sleep(STALE_DELAY).await;
        match self.fate(uuid, sent, &version).await {
            Ok(Fate::Made) => {
                tracing::info!("playlist change made, its answer was lost: {cause}");
                Ok(())
            }
            Ok(Fate::NotMade) => Err(Failed::NotMade(cause)),
            Ok(Fate::Changed) => {
                tracing::warn!("playlist changed elsewhere during a change without an answer");
                Err(Failed::Changed)
            }
            Err(e) => {
                tracing::warn!("playlist unreadable after a change without an answer: {e}");
                Err(Failed::Unsure { version, cause })
            }
        }
    }

    /// Reads the playlist again to know what became of `sent`. A replica may lag behind, on the
    /// version as on the tracks: only `Made` is believed at once.
    pub(in crate::tidal) async fn fate(
        &self,
        uuid: &str,
        sent: &[ListOp],
        before: &ListVersion,
    ) -> Result<Fate> {
        let positions = || sent.iter().map(ops::index);
        let (Some(first), Some(last)) = (positions().min(), positions().max()) else {
            return Ok(Fate::NotMade);
        };
        let mut fate = Fate::NotMade;
        for attempt in 0..VERSION_ATTEMPTS {
            if attempt > 0 {
                tokio::time::sleep(VERSION_DELAY).await;
            }
            let (now, tracks) = self.version_and_tracks(uuid, first, last).await?;
            fate = fate_of(sent, before, &now, |index| {
                tracks.get(index - first).copied()
            });
            if fate == Fate::Made {
                self.versions.note(uuid, &now.etag);
                break;
            }
        }
        Ok(fate)
    }
}

/// What is left to do from a given state of the playlist.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Left {
    /// To come back to where the operation started.
    pub undo: Vec<ListOp>,
    /// To finish it.
    pub rest: Vec<ListOp>,
}

/// Operation stopped by an error.
#[derive(Debug)]
pub struct Stopped {
    pub error: TidalError,
    next: Box<Next>,
}

#[derive(Debug)]
enum Next {
    Known(Left),
    Unsure {
        sent: Vec<ListOp>,
        version: ListVersion,
        if_made: Left,
        if_not: Left,
    },
    /// The playlist changed elsewhere: nothing more can be told of this operation, and the
    /// positions of the following ones no longer hold.
    Nothing,
}

impl Stopped {
    /// `failed` is the outcome of `sent`, a single request. What is left to do depends on whether
    /// it was made.
    pub fn new(failed: Failed, sent: Vec<ListOp>, if_made: Left, if_not: Left) -> Self {
        match failed {
            Failed::NotMade(error) => Self::at(error, if_not),
            Failed::Unsure { version, cause } => Self {
                error: cause,
                next: Box::new(Next::Unsure {
                    sent,
                    version,
                    if_made,
                    if_not,
                }),
            },
            Failed::Changed => Self::changed(),
        }
    }

    /// The operation is `sent` and nothing else.
    pub fn single(failed: Failed, sent: Vec<ListOp>) -> Self {
        let if_made = Left {
            undo: ops::undo(&sent),
            rest: Vec::new(),
        };
        let if_not = Left {
            undo: Vec::new(),
            rest: sent.clone(),
        };
        Self::new(failed, sent, if_made, if_not)
    }

    /// The state of the playlist is known, with `left` to do.
    pub fn at(error: TidalError, left: Left) -> Self {
        Self {
            error,
            next: Box::new(Next::Known(left)),
        }
    }

    pub fn changed() -> Self {
        Self {
            error: playlist_changed(),
            next: Box::new(Next::Nothing),
        }
    }

    /// Result of a series stopped by this operation. `undo`: what undoes the `applied` ones before
    /// it, `rest`: the ones after it.
    pub fn result(
        self,
        applied: usize,
        skipped: usize,
        undo: Vec<ListOp>,
        rest: Vec<ListOp>,
    ) -> ListOpsResult {
        let (undo, rest) = match *self.next {
            Next::Known(left) => (
                ListPlan::of([left.undo, undo].concat()),
                ListPlan::of([left.rest, rest].concat()),
            ),
            Next::Unsure {
                sent,
                version,
                if_made,
                if_not,
            } => {
                let plan = |if_made, done_if_made, if_not, ops| ListPlan {
                    unsure: Some(Unsure {
                        sent: sent.clone(),
                        version: version.clone(),
                        if_made,
                        done_if_made,
                        if_not,
                    }),
                    ops,
                };
                // Nothing left of the operation once `sent` is made: that is what finished it.
                let done = if if_made.rest.is_empty() {
                    sent.len()
                } else {
                    0
                };
                (
                    Some(plan(if_made.undo, 0, if_not.undo, undo)),
                    Some(plan(if_made.rest, done, if_not.rest, rest)),
                )
            }
            Next::Nothing => (ListPlan::of(undo), None),
        };
        ListOpsResult {
            applied,
            skipped,
            undo,
            rest,
            error: Some(self.error.to_string()),
        }
    }
}

/// The operations of a plan once the fate of its `unsure` change is known, and how many of them it
/// turns out to have done already.
pub fn resolved(unsure: Unsure, then: Vec<ListOp>, made: bool) -> (Vec<ListOp>, usize) {
    let (first, done) = if made {
        (unsure.if_made, unsure.done_if_made)
    } else {
        (unsure.if_not, 0)
    };
    ([first, then].concat(), done)
}

#[cfg(test)]
mod tests {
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

    fn version(etag: u32, count: Option<usize>) -> ListVersion {
        ListVersion {
            etag: format!("\"{etag}\""),
            count: count.map(|n| u32::try_from(n).unwrap()),
        }
    }

    /// Fate of `sent` for a playlist of `before` tracks, now `now` in a new version.
    fn fate(sent: &[ListOp], before: usize, now: &[u64]) -> Fate {
        let at = |index: usize| now.get(index).copied().map(TrackId);
        let (old, new) = (version(1, Some(before)), version(2, Some(now.len())));
        assert_eq!(fate_of(sent, &old, &old, at), Fate::NotMade, "same version");
        fate_of(sent, &old, &new, at)
    }

    /// Same, without the number of tracks.
    fn fate_uncounted(sent: &[ListOp], now: &[u64]) -> Fate {
        let at = |index: usize| now.get(index).copied().map(TrackId);
        fate_of(sent, &version(1, None), &version(2, Some(now.len())), at)
    }

    #[test]
    fn an_insertion_is_made_when_its_track_is_there_in_a_new_version() {
        let sent = [insert(1, 9)];
        assert_eq!(fate(&sent, 2, &[1, 9, 2]), Fate::Made);
        assert_eq!(fate(&sent, 2, &[1, 2]), Fate::Changed);
        assert_eq!(fate(&sent, 2, &[1, 2, 3]), Fate::Changed);
        assert_eq!(fate(&sent, 2, &[1]), Fate::Changed);
        // The same track was there already, and something else changed.
        assert_eq!(fate(&sent, 3, &[1, 9, 2]), Fate::Changed);
        assert_eq!(fate_uncounted(&sent, &[1, 9, 2]), Fate::Made);
        assert_eq!(fate_uncounted(&sent, &[1, 2]), Fate::Changed);
    }

    #[test]
    fn a_removal_is_made_when_its_tracks_are_gone() {
        let sent = [remove(3, 4), remove(1, 2)];
        assert_eq!(fate(&sent, 5, &[1, 3, 5]), Fate::Made);
        assert_eq!(fate(&sent, 4, &[1, 3]), Fate::Made, "end of the playlist");
        assert_eq!(fate(&sent, 5, &[1, 2, 3, 4, 5]), Fate::Changed);
        assert_eq!(fate(&sent, 5, &[5, 4, 3, 2, 1]), Fate::Changed, "moved");
        assert_eq!(fate_uncounted(&sent, &[1, 3, 5]), Fate::Made);
        assert_eq!(fate_uncounted(&sent, &[1, 2, 3, 4, 5]), Fate::Changed);
    }

    /// Duplicates side by side, as a clean-up removes them: the next one takes the place of the
    /// removed one.
    #[test]
    fn a_removal_is_made_even_if_the_same_track_comes_up() {
        assert_eq!(fate(&[remove(1, 2)], 4, &[1, 2, 3]), Fate::Made);
        let both = [remove(4, 5), remove(1, 2)];
        assert_eq!(fate(&both, 7, &[1, 2, 3, 5, 6]), Fate::Made);
        assert_eq!(fate(&[remove(1, 2)], 4, &[1, 2, 2, 3]), Fate::Changed);
    }

    fn unsure() -> Failed {
        Failed::Unsure {
            version: version(1, Some(3)),
            cause: TidalError::Decode("cut".into()),
        }
    }

    #[test]
    fn a_change_in_doubt_is_looked_up_before_going_on() {
        let stopped = Stopped::single(unsure(), vec![insert(2, 12)]);
        let result = stopped.result(1, 0, vec![remove(1, 11)], vec![insert(3, 13)]);
        assert_eq!(result.applied, 1);

        let rest = result.rest.unwrap();
        let doubt = rest.unsure.unwrap();
        assert_eq!(doubt.sent, [insert(2, 12)]);
        // Made: not a second time, and it counts.
        let made = resolved(doubt.clone(), rest.ops.clone(), true);
        assert_eq!(made, (vec![insert(3, 13)], 1));
        let not = resolved(doubt, rest.ops, false);
        assert_eq!(not, (vec![insert(2, 12), insert(3, 13)], 0));

        let undo = result.undo.unwrap();
        let doubt = undo.unsure.unwrap();
        let made = resolved(doubt.clone(), undo.ops.clone(), true);
        assert_eq!(made, (vec![remove(2, 12), remove(1, 11)], 0));
        assert_eq!(
            resolved(doubt, undo.ops, false),
            (vec![remove(1, 11)], 0),
            "nothing of it to take back"
        );
    }

    /// A replacement being taken back when the answer is lost: once made, there is nothing of it to
    /// undo, and nothing that "Undo" did either.
    #[test]
    fn what_undoes_itself_is_not_counted_as_undone() {
        let left = |undo: &[ListOp], rest: &[ListOp]| Left {
            undo: undo.to_vec(),
            rest: rest.to_vec(),
        };
        let taking_back = remove(1, 9);
        let before = left(&[], &[insert(1, 9)]);
        let both = left(&[taking_back], &[remove(2, 2)]);
        let result = Stopped::new(unsure(), vec![taking_back], before, both).result(
            1,
            0,
            vec![insert(4, 4)],
            vec![],
        );
        let undo = result.undo.unwrap();
        let doubt = undo.unsure.unwrap();
        let made = resolved(doubt.clone(), undo.ops.clone(), true);
        assert_eq!(made, (vec![insert(4, 4)], 0));
        let not = resolved(doubt, undo.ops, false);
        assert_eq!(not, (vec![taking_back, insert(4, 4)], 0));

        // Taken back, the replacement is still to be done.
        let rest = result.rest.unwrap();
        let made = resolved(rest.unsure.unwrap(), rest.ops, true);
        assert_eq!(made, (vec![insert(1, 9)], 0));
    }

    #[test]
    fn a_change_that_was_not_made_is_only_left_to_do() {
        let failed = Failed::NotMade(TidalError::Decode("refused".into()));
        let result = Stopped::single(failed, vec![insert(2, 12)]).result(0, 0, vec![], vec![]);
        assert_eq!(result.undo, None);
        assert_eq!(result.rest, ListPlan::of(vec![insert(2, 12)]));
    }

    #[test]
    fn nothing_goes_on_in_a_playlist_changed_elsewhere() {
        let stopped = Stopped::single(Failed::Changed, vec![insert(2, 12)]);
        let result = stopped.result(1, 0, vec![remove(1, 11)], vec![insert(3, 13)]);
        assert_eq!(result.rest, None);
        assert_eq!(result.undo, ListPlan::of(vec![remove(1, 11)]));
        assert!(result.error.is_some());
    }

    /// What the real service says of changes made or not, and a plan in doubt that is not done
    /// twice. `cargo test live_lost_answer -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "network and TIDAL session required, creates then deletes a playlist"]
    async fn live_lost_answer() {
        let client = crate::tidal::live_tests::client().await;
        let album = client.album(crate::tidal::live_tests::ALBUM_ID).await;
        let ids: Vec<TrackId> = album.unwrap().tracks.iter().map(|t| t.id).take(4).collect();
        let uuid = client
            .create_playlist("Seaglass test (à supprimer)", "Créée par un test")
            .await
            .unwrap();
        let result = check_fates(&client, &uuid, &ids).await;
        let deleted = client.delete_playlist(&uuid).await;
        result.unwrap();
        deleted.unwrap();
    }

    async fn check_fates(
        client: &TidalClient,
        uuid: &str,
        ids: &[TrackId],
    ) -> std::result::Result<(), String> {
        let err = |e: TidalError| e.to_string();
        let &[a, b, c, d] = ids else {
            return Err("4 tracks expected".into());
        };
        let expect = async |sent: &[ListOp], before: &ListVersion, fate: Fate| {
            let found = client.fate(uuid, sent, before).await.map_err(err)?;
            println!("{sent:?}: {found:?}");
            if found == fate {
                Ok(())
            } else {
                Err(format!("{sent:?}: {found:?}, expected {fate:?}"))
            }
        };
        let tracks = async || {
            let (version, now) = client.version_and_tracks(uuid, 0, 9).await.map_err(err)?;
            println!("{version:?}: {now:?}");
            if version.count.map(|n| n as usize) != Some(now.len()) {
                return Err("the number of tracks is not the one of the version".to_owned());
            }
            Ok(now)
        };
        client
            .add_to_playlist(uuid, &[a, b, c])
            .await
            .map_err(err)?;

        let before = client.fresh_version(uuid).await.map_err(err)?;
        let added = [insert(1, d.0)];
        expect(&added, &before, Fate::NotMade).await?;
        client.insert_in_playlist(uuid, 1, d).await.map_err(err)?;
        expect(&added, &before, Fate::Made).await?;
        let after = client.fresh_version(uuid).await.map_err(err)?;
        // The track is there, but from before this change.
        expect(&added, &after, Fate::NotMade).await?;

        // "Continue" after a lost answer: `d` is not added twice, what follows is.
        let plan = ListPlan {
            unsure: Some(Unsure {
                sent: added.to_vec(),
                version: before,
                if_made: Vec::new(),
                done_if_made: 1,
                if_not: added.to_vec(),
            }),
            ops: vec![insert(4, a.0)],
        };
        let result = client.apply_playlist_plan(uuid, plan).await;
        println!("continued: {result:?}");
        let now = tracks().await?;
        if (result.applied, &result.error) != (2, &None) || now != [a, d, b, c, a] {
            return Err(format!("continued: {now:?}"));
        }

        let before = client.fresh_version(uuid).await.map_err(err)?;
        let removed = client
            .remove_many_from_playlist(uuid, &[(4, a), (1, d)])
            .await
            .map_err(err)?;
        let gone = [remove(4, a.0), remove(1, d.0)];
        expect(&gone, &before, Fate::Made).await?;
        expect(&[insert(0, d.0)], &before, Fate::Changed).await?;
        let undone = client
            .apply_playlist_plan(uuid, removed.undo.unwrap_or_default())
            .await;
        let now = tracks().await?;
        if undone.applied != 2 || now != [a, d, b, c, a] {
            return Err(format!("undone: {undone:?}, {now:?}"));
        }

        // The same track twice in a row: the second one takes the place of the first.
        client.insert_in_playlist(uuid, 1, d).await.map_err(err)?;
        let before = client.fresh_version(uuid).await.map_err(err)?;
        client.remove_from_playlist(uuid, 1, d).await.map_err(err)?;
        expect(&[remove(1, d.0)], &before, Fate::Made).await?;
        if tracks().await? != [a, d, b, c, a] {
            return Err("one of the two should be left".into());
        }
        Ok(())
    }
}
