//! Playlist changes whose answer was lost (#450): a timeout or a cut between the request and its
//! answer says nothing about what TIDAL did. The playlist is read again and tells: the version
//! (ETag) moves with every change, and the tracks at the positions concerned say whose it was.
//!
//! When it cannot be read either, the doubt goes to the UI with the operations left
//! ([`Unsure`]): "Continue" and "Undo" look it up before anything else.

use reqwest::Response;

use super::super::cleanup::ops;
use super::super::models::{ListOp, ListOpsResult, ListPlan, TrackId, Unsure};
use super::super::{Result, TidalClient, TidalError, versions};
use super::{STALE_DELAY, VERSION_ATTEMPTS, VERSION_DELAY, playlist_changed};

/// Why a playlist change did not go through, as far as is known.
#[derive(Debug)]
pub enum Failed {
    /// Nothing changed.
    NotMade(TidalError),
    /// Sent for the version `etag`, its answer lost to `cause`, and the playlist could not be read
    /// again: made or not.
    Unsure { etag: String, cause: TidalError },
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

/// `newer`: the playlist has another version than the one `sent` was for. `at`: its track at a
/// position now.
fn fate_of(sent: &[ListOp], newer: bool, at: impl Fn(usize) -> Option<TrackId>) -> Fate {
    if !newer {
        return Fate::NotMade;
    }
    let there = |op: &ListOp| match *op {
        ListOp::Insert { index, track_id }
        | ListOp::Remove { index, track_id }
        | ListOp::Replace {
            index,
            with: track_id,
            ..
        } => at(index) == Some(track_id),
    };
    // A removal takes several tracks at once: the ones that follow come up in their place.
    let made = match sent.first() {
        Some(ListOp::Remove { .. }) => !sent.iter().all(there),
        _ => sent.iter().all(there),
    };
    if made { Fate::Made } else { Fate::Changed }
}

impl TidalClient {
    /// `Ok` if `sent`, a single request made for the version `etag`, went through although its
    /// answer was lost to `cause`.
    pub(super) async fn look_up(
        &self,
        uuid: &str,
        sent: &[ListOp],
        etag: String,
        cause: TidalError,
    ) -> std::result::Result<(), Failed> {
        // Time for the replicas to know about it.
        tokio::time::sleep(STALE_DELAY).await;
        match self.fate(uuid, sent, &etag).await {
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
                Err(Failed::Unsure { etag, cause })
            }
        }
    }

    /// Reads the playlist again to know what became of `sent`. A replica may lag behind, on the
    /// version as on the tracks: only `Made` is believed at once.
    pub(in crate::tidal) async fn fate(
        &self,
        uuid: &str,
        sent: &[ListOp],
        etag: &str,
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
            let (now, tracks) = self.etag_and_tracks(uuid, first, last).await?;
            let newer = versions::is_newer(&now, etag);
            fate = fate_of(sent, newer, |index| tracks.get(index - first).copied());
            if fate == Fate::Made {
                self.versions.note(uuid, &now);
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
        etag: String,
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
            Failed::Unsure { etag, cause } => Self {
                error: cause,
                next: Box::new(Next::Unsure {
                    sent,
                    etag,
                    if_made,
                    if_not,
                }),
            },
            Failed::Changed => Self::changed(playlist_changed()),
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

    pub fn changed(error: TidalError) -> Self {
        Self {
            error,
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
                etag,
                if_made,
                if_not,
            } => {
                let plan = |if_made, if_not, ops| ListPlan {
                    unsure: Some(Unsure {
                        sent: sent.clone(),
                        etag: etag.clone(),
                        if_made,
                        if_not,
                    }),
                    ops,
                };
                (
                    Some(plan(if_made.undo, if_not.undo, undo)),
                    Some(plan(if_made.rest, if_not.rest, rest)),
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
    let first = if made { unsure.if_made } else { unsure.if_not };
    let done = if made && first.is_empty() {
        unsure.sent.len()
    } else {
        0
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

    fn fate(sent: &[ListOp], newer: bool, now: &[u64]) -> Fate {
        fate_of(sent, newer, |index| now.get(index).copied().map(TrackId))
    }

    #[test]
    fn an_insertion_is_made_when_its_track_is_there_in_a_new_version() {
        let sent = [insert(1, 9)];
        assert_eq!(fate(&sent, true, &[1, 9, 2]), Fate::Made);
        // The same track was there already: the version tells.
        assert_eq!(fate(&sent, false, &[1, 9, 2]), Fate::NotMade);
        assert_eq!(fate(&sent, false, &[1, 2]), Fate::NotMade);
        assert_eq!(fate(&sent, true, &[1, 2]), Fate::Changed);
        assert_eq!(fate(&sent, true, &[1]), Fate::Changed);
    }

    #[test]
    fn a_removal_is_made_when_its_tracks_are_gone() {
        let sent = [remove(3, 4), remove(1, 2)];
        assert_eq!(fate(&sent, true, &[1, 3, 5]), Fate::Made);
        assert_eq!(fate(&sent, true, &[1]), Fate::Made, "end of the playlist");
        assert_eq!(fate(&sent, false, &[1, 2, 3, 4, 5]), Fate::NotMade);
        assert_eq!(fate(&sent, true, &[1, 2, 3, 4, 5]), Fate::Changed);
        // The next track is one of the same: only one of the two moved up in its place.
        assert_eq!(fate(&sent, true, &[1, 2, 5]), Fate::Made);
    }

    fn unsure() -> Failed {
        Failed::Unsure {
            etag: "\"1\"".into(),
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
        let expect = async |sent: &[ListOp], etag: &str, fate: Fate| {
            let found = client.fate(uuid, sent, etag).await.map_err(err)?;
            println!("{sent:?}: {found:?}");
            if found == fate {
                Ok(())
            } else {
                Err(format!("{sent:?}: {found:?}, expected {fate:?}"))
            }
        };
        let tracks = async || {
            let (_, now) = client.etag_and_tracks(uuid, 0, 9).await.map_err(err)?;
            Ok::<_, String>(now)
        };
        client
            .add_to_playlist(uuid, &[a, b, c])
            .await
            .map_err(err)?;

        let before = client.fresh_etag(uuid).await.map_err(err)?;
        let added = [insert(1, d.0)];
        expect(&added, &before, Fate::NotMade).await?;
        client.insert_in_playlist(uuid, 1, d).await.map_err(err)?;
        expect(&added, &before, Fate::Made).await?;
        let after = client.fresh_etag(uuid).await.map_err(err)?;
        // The track is there, but from before this change.
        expect(&added, &after, Fate::NotMade).await?;

        // "Continue" after a lost answer: `d` is not added twice, what follows is.
        let plan = ListPlan {
            unsure: Some(Unsure {
                sent: added.to_vec(),
                etag: before,
                if_made: Vec::new(),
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

        let before = client.fresh_etag(uuid).await.map_err(err)?;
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
        Ok(())
    }
}
