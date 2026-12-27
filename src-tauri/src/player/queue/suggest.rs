//! Suggested tracks mixed into a shuffled list (#379): when one is due, which one, and what
//! becomes of it. The player asks TIDAL for them (`player/suggest.rs`).
//!
//! The pending suggestion plays after the manual queue and before the rest of the context. It
//! never enters `context` nor `order`: the shuffle goes on around it as if it were not there.

use std::collections::HashSet;

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::entry::{Entry, Origin};
use super::{HISTORY_MAX, PlaySource, Queue, RADIO_RECENT, Repeat};
use crate::tidal::models::TrackId;

/// Drawn among the first tracks offered: the closest ones, without always being the same.
const AMONG: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Suggestions {
    /// Plays after the manual queue, before the rest of the context.
    pub(super) pending: Option<TrackId>,
    /// Tracks of the list started since the last suggestion.
    since: u32,
    /// Already suggested for this list, heard or not: never twice.
    given: Vec<TrackId>,
}

impl Suggestions {
    /// A list starts on its first track.
    pub(super) fn new_list() -> Self {
        Self {
            since: 1,
            ..Self::default()
        }
    }

    /// The count starts again from the current track, without a pending suggestion.
    pub(super) fn restart(&mut self) {
        self.pending = None;
        self.since = 1;
    }

    pub(super) fn track_started(&mut self) {
        self.since = self.since.saturating_add(1);
    }

    /// Previous left a track of the list: it counts again when it starts again.
    pub(super) fn track_undone(&mut self) {
        self.since = self.since.saturating_sub(1);
    }

    /// Previous went back to a suggestion: the tracks heard after it no longer count, and the one
    /// that was to follow them would come right after it.
    pub(super) fn back_to_one(&mut self) {
        self.pending = None;
        self.since = 0;
    }

    /// Bounds the list, also when it comes from the disk or from another device.
    pub(super) fn sanitize(&mut self) {
        let extra = self.given.len().saturating_sub(HISTORY_MAX);
        self.given.drain(..extra);
    }
}

impl Queue {
    /// The pending suggestion, first track of `upcoming_context`.
    pub fn suggestion(&self) -> Option<TrackId> {
        self.suggestions.pending
    }

    /// The current track is a suggestion.
    pub fn suggestion_playing(&self) -> bool {
        self.current.is_some_and(Entry::suggested)
    }

    /// The shuffle comes with suggestions, now or the next time it is on.
    pub fn suggests(&self) -> bool {
        self.suggests
    }

    /// Mixes and radios take none: they are suggestions already.
    pub fn takes_suggestions(&self) -> bool {
        self.radio.is_none()
            && !matches!(
                self.source,
                Some(PlaySource::Mix { .. } | PlaySource::Radio { .. })
            )
    }

    /// Chooses the shuffle with or without suggestions. Without, the pending one goes away:
    /// returns `true` if there was one.
    pub fn set_suggests(&mut self, on: bool) -> bool {
        self.suggests = on;
        !on && self.drop_suggestion()
    }

    /// Playlist the list comes from: TIDAL has suggestions for it as a whole.
    pub fn playlist(&self) -> Option<&str> {
        match &self.source {
            Some(PlaySource::Playlist { uuid, .. }) => Some(uuid),
            _ => None,
        }
    }

    /// A suggestion is due right after the current track, one coming after `every` tracks of the
    /// list.
    pub fn wants_suggestion(&self, every: u32) -> bool {
        self.shuffle
            && self.suggests
            && self.repeat != Repeat::One
            && self.suggestions.pending.is_none()
            && self.suggestions.since >= every
            && self.takes_suggestions()
            && self.manual.is_empty()
            && self.current.is_some_and(Entry::in_context)
            && self.next_pos().is_some()
    }

    /// Puts one of `tracks`, asked for during `seed` (the current track), right after it. Refused
    /// if none is due anymore (`wants_suggestion`), or if every track is already in the list,
    /// recently heard or already suggested.
    pub fn suggest(
        &mut self,
        every: u32,
        seed: TrackId,
        tracks: &[TrackId],
        rng: &mut impl Rng,
    ) -> bool {
        if self.current() != Some(seed) || !self.wants_suggestion(every) {
            return false;
        }
        let known = self.not_to_suggest();
        let fresh: Vec<TrackId> = tracks
            .iter()
            .copied()
            .filter(|id| !known.contains(id))
            .take(AMONG)
            .collect();
        if fresh.is_empty() {
            return false;
        }
        let id = fresh[rng.random_range(0..fresh.len())];
        self.suggestions.pending = Some(id);
        self.suggestions.given.push(id);
        self.suggestions.sanitize();
        true
    }

    /// Tracks of the list, recently heard or already suggested. The player also leaves out their
    /// other editions, which only the cache can tell.
    pub fn not_to_suggest(&self) -> HashSet<TrackId> {
        let recent = self.history.iter().rev().take(RADIO_RECENT).map(|e| e.id);
        self.context
            .iter()
            .chain(&self.suggestions.given)
            .copied()
            .chain(recent)
            .collect()
    }

    /// The user removes the pending suggestion, if it is still `id`: the next one comes after as
    /// many tracks as usual.
    pub fn remove_suggestion(&mut self, id: TrackId) -> bool {
        self.suggestions.pending == Some(id) && self.drop_suggestion()
    }

    fn drop_suggestion(&mut self) -> bool {
        let dropped = self.suggestions.pending.is_some();
        if dropped {
            self.suggestions.pending = None;
            self.suggestions.since = 0;
        }
        dropped
    }

    /// A suggestion comes between two tracks of the list, not after the last one (repeat All
    /// turned off).
    pub(super) fn drop_suggestion_past_the_end(&mut self) {
        if self.next_pos().is_none() {
            self.suggestions.pending = None;
        }
    }

    /// Previous leaves the suggestion `id`: it can be pending again. Otherwise it is recalled
    /// through the manual queue like any other track: when the user's tracks would now play before
    /// it, or when no suggestion is expected here (shuffle or suggestions turned off, other list).
    pub(super) fn takes_back(&self, id: TrackId) -> bool {
        self.shuffle
            && self.suggests
            && self.manual.is_empty()
            && self.suggestions.pending.is_none()
            && self.suggestions.given.contains(&id)
    }

    /// Moves to the pending suggestion, if there is one.
    pub(super) fn play_suggestion(&mut self) -> Option<TrackId> {
        let id = self.suggestions.pending.take()?;
        self.suggestions.since = 0;
        self.push_history();
        self.current = Some(Entry::new(id, Origin::Suggested));
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    const EVERY: u32 = 3;

    use super::*;
    use crate::player::queue::QueuePart;
    use crate::tidal::models::RadioSeed;

    fn rng() -> StdRng {
        StdRng::seed_from_u64(11)
    }

    fn ids(range: std::ops::Range<u64>) -> Vec<TrackId> {
        range.map(TrackId).collect()
    }

    fn drain(q: &mut Queue) -> Vec<u64> {
        std::iter::from_fn(|| q.advance()).map(|t| t.0).collect()
    }

    fn upcoming(q: &Queue) -> Vec<u64> {
        q.upcoming_context(100).iter().map(|t| t.0).collect()
    }

    fn shuffled(source: Option<PlaySource>) -> Queue {
        let mut q = Queue::default();
        q.set_suggests(true);
        q.set_shuffle(true, &mut rng());
        q.set_context(ids(0..8), 0, source, &mut rng());
        q
    }

    /// Third track of a shuffled list of 8 (0 to 7), with the tracks it plays, in order.
    fn due() -> (Queue, Vec<u64>) {
        let mut q = shuffled(None);
        let order: Vec<u64> = q.play_order(100).iter().map(|t| t.0).collect();
        q.advance();
        q.advance();
        (q, order)
    }

    /// Same, with 100 waiting.
    fn pending() -> (Queue, Vec<u64>) {
        let (mut q, order) = due();
        let seed = q.current().unwrap();
        assert!(q.suggest(EVERY, seed, &ids(100..101), &mut rng()));
        (q, order)
    }

    #[test]
    fn one_is_due_after_three_tracks_of_the_list() {
        let mut q = shuffled(None);
        assert!(!q.wants_suggestion(EVERY));
        q.advance();
        assert!(!q.wants_suggestion(EVERY));
        q.advance();
        assert!(q.wants_suggestion(EVERY));
        // No answer: it stays due.
        q.advance();
        assert!(q.wants_suggestion(EVERY));
    }

    #[test]
    fn it_plays_next_then_the_list_goes_on() {
        let (mut q, order) = pending();
        assert_eq!(q.suggestion(), Some(TrackId(100)));
        assert!(!q.wants_suggestion(EVERY));
        assert_eq!(q.peek_next(), Some(TrackId(100)));
        assert_eq!(q.advance(), Some(TrackId(100)));
        assert!(q.suggestion_playing());
        assert_eq!(q.suggestion(), None);
        // It comes from nowhere the UI can link to.
        assert_eq!(q.source(), None);
        for &id in &order[3..6] {
            assert!(!q.wants_suggestion(EVERY));
            assert_eq!(q.advance(), Some(TrackId(id)));
            assert!(!q.suggestion_playing());
        }
        assert!(q.wants_suggestion(EVERY));
        assert_eq!(drain(&mut q), order[6..]);
    }

    #[test]
    fn only_new_tracks_are_suggested() {
        let (mut q, _) = due();
        let seed = q.current().unwrap();
        assert!(
            !q.suggest(EVERY, seed, &ids(0..8), &mut rng()),
            "in the list"
        );
        assert!(!q.suggest(EVERY, seed, &[], &mut rng()));
        assert!(
            !q.suggest(EVERY, TrackId(99), &ids(100..101), &mut rng()),
            "stale"
        );
        assert!(q.suggest(EVERY, seed, &ids(0..101), &mut rng()));
        assert!(q.suggestion().unwrap().0 >= 8);
    }

    #[test]
    fn the_same_track_is_never_suggested_twice() {
        let (mut q, _) = pending();
        assert!(q.remove_suggestion(TrackId(100)));
        for _ in 0..3 {
            q.advance();
        }
        let seed = q.current().unwrap();
        assert!(q.wants_suggestion(EVERY));
        assert!(!q.suggest(EVERY, seed, &ids(100..101), &mut rng()));
        assert!(q.suggest(EVERY, seed, &ids(100..102), &mut rng()));
        assert_eq!(q.suggestion(), Some(TrackId(101)));
    }

    #[test]
    fn a_track_heard_recently_is_not_suggested() {
        let mut q = Queue::default();
        q.set_context(ids(100..101), 0, None, &mut rng());
        q.set_shuffle(true, &mut rng());
        q.set_context(ids(0..8), 0, None, &mut rng());
        q.advance();
        q.advance();
        let seed = q.current().unwrap();
        assert!(!q.suggest(EVERY, seed, &ids(100..101), &mut rng()));
    }

    #[test]
    fn it_is_drawn_among_the_closest_tracks() {
        let mut drawn = HashSet::new();
        for n in 0..200 {
            let (mut q, _) = due();
            let seed = q.current().unwrap();
            assert!(q.suggest(EVERY, seed, &ids(100..200), &mut StdRng::seed_from_u64(n)));
            drawn.insert(q.suggestion().unwrap());
        }
        assert_eq!(drawn, ids(100..110).into_iter().collect());
    }

    #[test]
    fn no_suggestion_where_it_makes_no_sense() {
        let (mut q, _) = due();
        q.set_repeat(Repeat::One);
        assert!(!q.wants_suggestion(EVERY));
        q.set_repeat(Repeat::Off);
        q.add_to_queue(TrackId(50));
        assert!(!q.wants_suggestion(EVERY), "the user's queue comes first");
        q.remove_manual(0);
        assert!(q.wants_suggestion(EVERY));
        drain(&mut q);
        assert!(!q.wants_suggestion(EVERY), "nothing follows");
        q.set_repeat(Repeat::All);
        assert!(q.wants_suggestion(EVERY));

        for source in [
            PlaySource::Mix {
                id: "a".into(),
                title: "Mix".into(),
            },
            PlaySource::Radio {
                seed: RadioSeed::Track,
                id: 1,
                title: "Radio".into(),
            },
        ] {
            let mut q = shuffled(Some(source));
            q.advance();
            q.advance();
            assert!(!q.wants_suggestion(EVERY));
            assert!(!q.takes_suggestions());
        }

        let mut q = Queue::default();
        q.set_suggests(true);
        q.set_context(ids(0..8), 0, None, &mut rng());
        assert!(q.takes_suggestions());
        q.advance();
        q.advance();
        assert!(!q.wants_suggestion(EVERY), "not shuffled");
    }

    #[test]
    fn the_users_queue_goes_first() {
        let (mut q, order) = pending();
        q.add_to_queue(TrackId(50));
        assert_eq!(q.peek_next(), Some(TrackId(50)));
        assert_eq!(drain(&mut q)[..3], [50, 100, order[3]]);
    }

    #[test]
    fn it_is_the_first_upcoming_track() {
        let (mut q, order) = pending();
        assert_eq!(upcoming(&q), [&[100], &order[3..]].concat());
        assert_eq!(q.upcoming_context(1), [TrackId(100)]);
        assert!(q.upcoming_context(0).is_empty());
        assert_eq!(q.play_order(2)[1], TrackId(100));
        assert!(q.referenced_ids().contains(&TrackId(100)));

        assert_eq!(q.jump_to(QueuePart::Upcoming, 0, TrackId(order[3])), None);
        let mut played = q.clone();
        let id = TrackId(100);
        assert_eq!(played.jump_to(QueuePart::Upcoming, 0, id), Some(id));
        assert!(played.suggestion_playing());
        assert_eq!(upcoming(&played), order[3..]);

        // Skipped to reach a further track, like the tracks of the list before it.
        let id = TrackId(order[4]);
        assert_eq!(q.jump_to(QueuePart::Upcoming, 2, id), Some(id));
        assert_eq!(q.suggestion(), None);
        assert_eq!(upcoming(&q), order[5..]);
        assert!(!q.wants_suggestion(EVERY));
    }

    #[test]
    fn previous_goes_back_through_it_and_next_returns() {
        let (mut q, order) = pending();
        q.advance();
        q.advance();
        assert_eq!(q.current(), Some(TrackId(order[3])));
        assert_eq!(q.previous(), Some(TrackId(100)));
        assert!(q.suggestion_playing());
        assert_eq!(q.previous(), Some(TrackId(order[2])));
        assert_eq!(q.suggestion(), Some(TrackId(100)));
        assert_eq!(q.previous(), Some(TrackId(order[1])));
        assert_eq!(q.manual().count(), 0);
        // Every track once, none skipped.
        assert_eq!(
            drain(&mut q),
            [&[100], &order[2..]].concat(),
            "the suggestion follows the track played"
        );
    }

    #[test]
    fn previous_goes_back_through_it_at_the_start_of_the_order() {
        // Repeat All: the suggestion came between the last track and the first.
        let (mut q, order) = due();
        q.set_repeat(Repeat::All);
        for _ in 0..5 {
            q.advance();
        }
        let seed = q.current().unwrap();
        assert_eq!(seed, TrackId(order[7]));
        assert!(q.suggest(EVERY, seed, &ids(100..101), &mut rng()));
        q.advance();
        assert_eq!(q.advance(), Some(TrackId(order[0])));
        assert_eq!(q.previous(), Some(TrackId(100)));
        assert_eq!(q.previous(), Some(TrackId(order[7])));
        let next: Vec<u64> = (0..3).filter_map(|_| q.advance()).map(|t| t.0).collect();
        assert_eq!(next, [100, order[0], order[1]]);

        // Shuffled again since: the current track is the first of the order.
        let (mut q, order) = pending();
        q.advance();
        q.advance();
        q.set_shuffle(false, &mut rng());
        q.set_shuffle(true, &mut rng());
        let rest = upcoming(&q);
        assert_eq!(q.previous(), Some(TrackId(100)));
        assert_eq!(drain(&mut q), [&[order[3]], &rest[..]].concat());
    }

    /// Next returns to the suggestion left, even with tracks of the user's waiting.
    #[test]
    fn previous_then_next_returns_to_it_before_the_users_queue() {
        let (mut q, order) = pending();
        q.advance();
        q.add_to_queue(TrackId(50));
        assert_eq!(q.previous(), Some(TrackId(order[2])));
        assert_eq!(drain(&mut q)[..3], [100, 50, order[3]]);
    }

    /// Once left, it does not become a suggestion of a list or of a mode it was not made for:
    /// it is recalled like any other track.
    #[test]
    fn previous_does_not_suggest_it_elsewhere() {
        let mix = PlaySource::Mix {
            id: "a".into(),
            title: "Mix".into(),
        };
        let left = |change: &dyn Fn(&mut Queue)| {
            let (mut q, _) = pending();
            q.advance();
            change(&mut q);
            while q.suggestion_playing() || !q.history.iter().all(|e| !e.suggested()) {
                assert!(q.previous().is_some());
            }
            assert_eq!(q.suggestion(), None);
            assert_eq!(q.advance(), Some(TrackId(100)), "Next returns to it");
            q
        };
        left(&|q| q.set_shuffle(false, &mut rng()));
        left(&|q| assert!(!q.set_suggests(false)));
        left(&|q| assert!(q.clear_upcoming()));
        left(&|q| {
            q.set_context(ids(20..25), 0, Some(mix.clone()), &mut rng());
        });
        let mut q = left(&|q| {
            q.set_context(ids(20..25), 0, None, &mut rng());
        });
        assert_eq!(q.advance(), Some(TrackId(20)), "then the track left");

        // And a new list discards it.
        let (mut q, _) = pending();
        q.advance();
        q.set_shuffle(false, &mut rng());
        q.previous();
        q.set_context(ids(20..22), 0, None, &mut rng());
        assert_eq!(drain(&mut q), [21]);
    }

    #[test]
    fn it_does_not_play_after_the_end_of_the_list() {
        let (mut q, order) = due();
        q.set_repeat(Repeat::All);
        while q.current() != Some(TrackId(order[7])) {
            q.advance();
        }
        let seed = q.current().unwrap();
        assert!(q.suggest(EVERY, seed, &ids(100..101), &mut rng()));
        q.set_repeat(Repeat::Off);
        assert_eq!(q.suggestion(), None);
        assert!(q.at_end());

        let (mut q, _) = pending();
        q.set_repeat(Repeat::All);
        q.set_repeat(Repeat::Off);
        assert_eq!(q.suggestion(), Some(TrackId(100)), "tracks still follow");
    }

    #[test]
    fn previous_takes_back_the_count() {
        let mut q = shuffled(None);
        q.advance();
        q.previous();
        q.advance();
        assert!(!q.wants_suggestion(EVERY), "two tracks heard");

        let (mut q, _) = pending();
        for _ in 0..4 {
            q.advance();
        }
        assert!(q.wants_suggestion(EVERY));
        for _ in 0..3 {
            q.previous();
        }
        assert!(q.suggestion_playing());
        q.advance();
        assert!(!q.wants_suggestion(EVERY), "one track since the suggestion");
    }

    /// Going back then forward counts every track once, also across the user's own tracks.
    #[test]
    fn previous_and_next_across_the_users_queue_keep_the_count() {
        let mut q = shuffled(None);
        q.add_to_queue(TrackId(50));
        q.advance();
        q.advance();
        assert_eq!(q.suggestions.since, 2);
        assert_eq!(q.previous(), Some(TrackId(50)));
        assert_eq!(q.suggestions.since, 1, "the track left is no longer heard");
        q.advance();
        assert_eq!(q.suggestions.since, 2);
        assert!(!q.wants_suggestion(EVERY));
        q.previous();
        q.previous();
        assert_eq!(q.suggestions.since, 1, "back on the first track");

        // Back from the first track of a list to the one before it.
        let mut q = shuffled(None);
        q.set_context(ids(20..25), 0, None, &mut rng());
        q.previous();
        q.advance();
        assert_eq!(q.suggestions.since, 1);
    }

    #[test]
    fn a_change_of_list_or_of_mode_forgets_it() {
        let (mut q, _) = pending();
        q.set_shuffle(false, &mut rng());
        assert_eq!(q.suggestion(), None);

        let (mut q, _) = pending();
        q.set_context(ids(20..25), 0, None, &mut rng());
        assert_eq!(q.suggestion(), None);
        assert!(!q.wants_suggestion(EVERY));

        let (mut q, _) = pending();
        assert!(q.clear_upcoming());
        assert_eq!(q.suggestion(), None);
        assert_eq!(q.peek_next(), None);
    }

    #[test]
    fn removing_it_starts_the_count_again() {
        let (mut q, order) = pending();
        assert!(!q.remove_suggestion(TrackId(101)));
        assert!(q.remove_suggestion(TrackId(100)));
        assert!(!q.remove_suggestion(TrackId(100)));
        assert_eq!(q.peek_next(), Some(TrackId(order[3])));
        assert!(!q.wants_suggestion(EVERY));
        q.advance();
        q.advance();
        assert!(!q.wants_suggestion(EVERY));
        q.advance();
        assert!(q.wants_suggestion(EVERY));
    }

    /// The end-of-queue sleep timer waits for it (gitea#436).
    #[test]
    fn the_queue_does_not_end_before_it() {
        let (mut q, order) = pending();
        let last = order.len() - 1;
        q.advance();
        while q.current() != Some(TrackId(order[last - 1])) {
            q.advance();
        }
        let seed = q.current().unwrap();
        q.suggestions.since = EVERY;
        assert!(q.suggest(EVERY, seed, &ids(101..102), &mut rng()));
        q.pos = last;
        assert!(!q.at_end());
        q.drop_suggestion();
        assert!(q.at_end());
    }

    #[test]
    fn the_shuffle_can_go_without_them() {
        let (mut q, order) = pending();
        assert!(q.set_suggests(false), "the pending one goes away");
        assert_eq!(q.suggestion(), None);
        assert_eq!(upcoming(&q), order[3..]);
        for _ in 0..3 {
            q.advance();
            assert!(!q.wants_suggestion(EVERY));
        }
        // The choice outlives the list and the shuffle itself.
        q.set_shuffle(false, &mut rng());
        q.set_context(ids(20..28), 0, None, &mut rng());
        q.set_shuffle(true, &mut rng());
        assert!(!q.suggests());
        q.advance();
        q.advance();
        assert!(!q.wants_suggestion(EVERY));
        // Chosen again, one is due right away.
        assert!(!q.set_suggests(true));
        assert!(q.wants_suggestion(EVERY));
    }

    /// Previous from a suggestion once they are off: a recalled track like any other.
    #[test]
    fn without_them_previous_makes_none_pending() {
        let (mut q, _) = pending();
        q.advance();
        q.set_suggests(false);
        q.previous();
        assert_eq!(q.suggestion(), None);
        assert_eq!(q.advance(), Some(TrackId(100)));
    }

    #[test]
    fn only_a_playlist_has_its_own_suggestions() {
        let playlist = PlaySource::Playlist {
            uuid: "abc".into(),
            title: "Road".into(),
        };
        assert_eq!(shuffled(Some(playlist)).playlist(), Some("abc"));
        let album = PlaySource::Album {
            id: 1,
            title: "Blue".into(),
        };
        assert_eq!(shuffled(Some(album)).playlist(), None);
        assert_eq!(shuffled(None).playlist(), None);
    }

    #[test]
    fn it_comes_as_often_as_asked() {
        let mut q = shuffled(None);
        for heard in 1..6 {
            for every in [1, 2, 3, 5, 10] {
                assert_eq!(q.wants_suggestion(every), heard >= every, "{heard}/{every}");
            }
            q.advance();
        }
    }

    #[test]
    fn it_can_come_after_each_track() {
        let mut q = shuffled(None);
        let order = [vec![q.current().unwrap().0], upcoming(&q)].concat();
        for (n, id) in order[..3].iter().enumerate() {
            let seed = TrackId(*id);
            assert_eq!(q.current(), Some(seed));
            let one = [TrackId(100 + n as u64)];
            assert!(q.suggest(1, seed, &one, &mut rng()));
            assert_eq!(q.advance(), Some(one[0]));
            assert!(!q.wants_suggestion(1), "never two in a row");
            q.advance();
        }
    }

    #[test]
    fn previous_to_a_suggestion_does_not_bring_two_in_a_row() {
        for tracks_between in 1..3 {
            let (mut q, order) = pending();
            q.advance();
            let left: Vec<u64> = (0..tracks_between)
                .map(|_| q.advance().unwrap().0)
                .collect();
            assert_eq!(left, order[3..3 + left.len()]);
            let seed = q.current().unwrap();
            assert!(q.suggest(tracks_between, seed, &ids(101..102), &mut rng()));
            for _ in 0..tracks_between {
                q.previous();
            }
            assert!(q.suggestion_playing());
            assert_eq!(q.suggestion(), None);
            assert_eq!(drain(&mut q), order[3..]);
        }
    }

    /// The interval was made longer during the request.
    #[test]
    fn one_no_longer_due_is_refused() {
        let (mut q, _) = due();
        let seed = q.current().unwrap();
        assert!(!q.suggest(EVERY + 1, seed, &ids(100..101), &mut rng()));
        assert!(q.suggest(EVERY, seed, &ids(100..101), &mut rng()));
    }

    /// Automatic radio: its tracks are suggestions already, whatever list they follow.
    #[test]
    fn a_radio_after_the_list_takes_none() {
        let mut q = Queue::default();
        q.set_suggests(true);
        q.set_shuffle(true, &mut rng());
        q.set_context(ids(0..1), 0, None, &mut rng());
        assert!(q.takes_suggestions());
        assert!(q.extend_with_radio(TrackId(0), &ids(20..28)));
        assert!(!q.takes_suggestions());
        q.advance();
        assert!(!q.wants_suggestion(1));
    }

    /// A device on an older version must still take the queue over (gitea#414).
    #[test]
    fn older_versions_can_read_the_queue() {
        let (mut q, _) = pending();
        q.advance();
        let playing = serde_json::to_value(&q).unwrap();
        // They only know these origins, and ignore the fields they do not know.
        assert_eq!(
            playing["current"],
            serde_json::json!({"id": 100, "origin": "detached", "suggested": true})
        );
        assert_eq!(playing["history"][0]["origin"], "context");
        assert_eq!(playing["history"][0]["suggested"], serde_json::Value::Null);
        q.advance();
        let heard = serde_json::to_value(&q).unwrap();
        assert_eq!(heard["history"][3]["origin"], "detached");

        let back: Queue = serde_json::from_value(playing.clone()).unwrap();
        assert!(back.suggestion_playing());
        // And the other way: a queue saved before suggestions.
        let mut old = playing;
        old.as_object_mut().unwrap().remove("suggestions");
        old.as_object_mut().unwrap().remove("suggests");
        old["current"].as_object_mut().unwrap().remove("suggested");
        let back: Queue = serde_json::from_value(old).unwrap();
        assert!(!back.suggestion_playing());
        assert_eq!(back.suggestion(), None);
        assert!(!back.suggests(), "a plain shuffle until chosen otherwise");
    }

    #[test]
    fn it_is_saved_with_the_queue() {
        let (q, _) = pending();
        let json = serde_json::to_string(&q).unwrap();
        assert_eq!(serde_json::from_str::<Queue>(&json).unwrap(), q);
    }

    #[test]
    fn a_received_queue_is_bounded() {
        let (mut q, _) = pending();
        q.suggestions.given = ids(0..HISTORY_MAX as u64 + 5);
        assert!(q.sanitize_restored());
        assert_eq!(q.suggestions.given.len(), HISTORY_MAX);
        assert_eq!(q.suggestions.given[0], TrackId(5));
        // So is a long session.
        q.remove_suggestion(TrackId(100));
        q.suggestions.since = EVERY;
        let seed = q.current().unwrap();
        assert!(q.suggest(EVERY, seed, &ids(1000..1001), &mut rng()));
        assert_eq!(q.suggestions.given.len(), HISTORY_MAX);
        assert_eq!(q.suggestions.given.last(), Some(&TrackId(1000)));
    }
}
