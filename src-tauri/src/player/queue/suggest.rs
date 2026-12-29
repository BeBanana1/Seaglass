//! Suggested tracks mixed into a list (#379), shuffled or not (#438): when one is due, which one,
//! and what becomes of it. The player asks TIDAL for them (`player/suggest.rs`).
//!
//! The pending suggestion plays after the manual queue and before the rest of the context. It
//! never enters `context` nor `order`: the list goes on around it as if it were not there.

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
    /// Never written: asked for again at the next launch, or by the device that takes over.
    #[serde(skip)]
    reserve: Reserve,
}

/// Tracks TIDAL offered for the list, closest first (#437): a suggestion comes from here as soon
/// as it is due, even on a track skipped at once.
#[derive(Debug, Clone, Default, PartialEq)]
struct Reserve {
    tracks: Vec<TrackId>,
    /// They are the radio of a track, less and less close to what plays; otherwise they were
    /// offered for the whole list.
    radio: bool,
    /// Track during which they were last asked for, answered or not: a single request per track,
    /// even on failure.
    asked: Option<TrackId>,
}

/// List whose suggestions are a choice of its own (#475).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum SuggestionsFor {
    Album,
    Mix,
    Radio,
}

/// What to ask TIDAL for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// The current track, for its radio.
    pub seed: TrackId,
    /// The playlist whose recommendations come first, unless it had none left.
    pub playlist: Option<String>,
}

/// TIDAL's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub tracks: Vec<TrackId>,
    /// The radio of the track, not what goes with the whole list.
    pub radio: bool,
}

impl Suggestions {
    /// A list starts on its first track.
    pub(super) fn new_list() -> Self {
        Self {
            since: 1,
            ..Self::default()
        }
    }

    /// The same list starts again from another track (#437): someone who picks its tracks one
    /// after the other gets suggestions too. The pending one stays, unless `tracks` now holds it.
    pub(super) fn same_list(&mut self, tracks: &[TrackId]) {
        self.track_started();
        self.pending = self.pending.filter(|id| !tracks.contains(id));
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

    /// Tracks of the list that start before the next choice, one coming after `every` of them.
    fn next_choice_in(&self, every: u32) -> u32 {
        if self.pending.is_some() {
            every
        } else {
            every.saturating_sub(self.since)
        }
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

    /// The current track is a suggestion of the list that plays, not of an earlier one that
    /// Previous went back to.
    pub fn suggested_here(&self) -> bool {
        self.current
            .is_some_and(|c| c.suggested() && self.suggestions.given.contains(&c.id))
    }

    /// Suggestions are on for the list that plays: its own choice if it has one, otherwise the
    /// general one.
    pub fn suggests(&self) -> bool {
        match self.suggestions_only_for() {
            Some(_) => self.suggests_here == Some(true),
            None => self.suggests,
        }
    }

    /// The choice counts for this list only (#475), and it starts without suggestions. Mixes and
    /// radios are suggestions already, and the tracks of an album played in order follow each
    /// other (#438): the general choice, which outlives the list, was not made for them. A
    /// shuffled album is a list like any other, unless it was given its own choice before.
    pub fn suggestions_only_for(&self) -> Option<SuggestionsFor> {
        if self.radio.is_some() {
            return Some(SuggestionsFor::Radio);
        }
        match &self.source {
            Some(PlaySource::Mix { .. }) => Some(SuggestionsFor::Mix),
            Some(PlaySource::Radio { .. }) => Some(SuggestionsFor::Radio),
            Some(PlaySource::Album { .. }) if !self.shuffle || self.suggests_here.is_some() => {
                Some(SuggestionsFor::Album)
            }
            _ => None,
        }
    }

    /// Turns suggestions on or off, for this list only or for all those without a choice of their
    /// own (`suggestions_only_for`). Off, the pending one goes away: returns `true` if there was
    /// one.
    pub fn set_suggests(&mut self, on: bool) -> bool {
        if self.suggestions_only_for().is_some() {
            self.suggests_here = Some(on);
        } else {
            self.suggests = on;
            self.suggests_in_order = on;
        }
        if on {
            return false;
        }
        // The answer on its way is dropped: turned on again, they are asked for at once.
        if self.suggestions.reserve.tracks.is_empty() {
            self.suggestions.reserve.asked = None;
        }
        self.drop_suggestion()
    }

    /// A queue written before #438 (0.7.0): suggestions were a position of the shuffle button,
    /// and the choice was kept while shuffle was off, where it did nothing.
    pub(super) fn migrate_suggests(&mut self) {
        self.suggests &= self.suggests_in_order || self.shuffle;
        self.suggests_in_order = self.suggests;
    }

    /// A suggestion can come right after the current track, as far as the queue is concerned.
    fn has_room_for_a_suggestion(&self) -> bool {
        self.suggests()
            && self.repeat != Repeat::One
            && self.manual.is_empty()
            && self.current.is_some_and(Entry::in_context)
            && self.next_pos().is_some()
    }

    /// A suggestion is due right after the current track, one coming after `every` tracks of the
    /// list.
    pub fn wants_suggestion(&self, every: u32) -> bool {
        self.has_room_for_a_suggestion()
            && self.suggestions.pending.is_none()
            && self.suggestions.since >= every
    }

    /// What to ask TIDAL for now, once per track: at once when the list starts, then only during
    /// a track `heard` for a while, so that skipping quickly costs no request (#437). That is
    /// when nothing is left, or when the next suggestion is close and would come from the radio
    /// of an earlier track.
    pub fn ask_for_suggestions(&mut self, every: u32, heard: bool) -> Option<Wanted> {
        let seed = self
            .current()
            .filter(|_| self.has_room_for_a_suggestion())?;
        let close = self.suggestions.next_choice_in(every) <= 1;
        let reserve = &mut self.suggestions.reserve;
        let wanted = match reserve.asked {
            None => true,
            Some(asked) => {
                heard && asked != seed && (reserve.tracks.is_empty() || (reserve.radio && close))
            }
        };
        if !wanted {
            return None;
        }
        reserve.asked = Some(seed);
        let playlist = match &self.source {
            Some(PlaySource::Playlist { uuid, .. }) if !reserve.radio => Some(uuid.clone()),
            _ => None,
        };
        Some(Wanted { seed, playlist })
    }

    /// Answer to what was asked during `seed`. Refused if another list plays since; the tracks
    /// left from an earlier answer stay when this one is empty.
    pub fn offer_suggestions(&mut self, seed: TrackId, offered: Offered) -> bool {
        let reserve = &mut self.suggestions.reserve;
        if reserve.asked != Some(seed) || offered.tracks.is_empty() {
            return false;
        }
        reserve.tracks = offered.tracks;
        reserve.radio = offered.radio;
        true
    }

    /// Tracks that may be suggested later: the player keeps their metadata.
    pub fn suggestion_reserve(&self) -> &[TrackId] {
        &self.suggestions.reserve.tracks
    }

    /// Puts a track of the reserve right after the current one, if a suggestion is due
    /// (`wants_suggestion`). Those already in the list, recently heard, already suggested or no
    /// longer `allowed` leave the reserve.
    pub fn suggest(
        &mut self,
        every: u32,
        allowed: impl Fn(TrackId) -> bool,
        rng: &mut impl Rng,
    ) -> bool {
        if self.suggestions.reserve.tracks.is_empty() || !self.wants_suggestion(every) {
            return false;
        }
        let known = self.not_to_suggest();
        let tracks = &mut self.suggestions.reserve.tracks;
        tracks.retain(|&id| !known.contains(&id) && allowed(id));
        if tracks.is_empty() {
            return false;
        }
        let id = tracks.remove(rng.random_range(0..tracks.len().min(AMONG)));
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
    /// turned off, last track picked, play order changed).
    pub(super) fn drop_suggestion_past_the_end(&mut self) {
        if self.next_pos().is_none() {
            self.suggestions.pending = None;
        }
    }

    /// Previous leaves the suggestion `id`: it can be pending again. Otherwise it is recalled
    /// through the manual queue like any other track: when the user's tracks would now play before
    /// it, or when no suggestion is expected here (turned off, other list).
    pub(super) fn takes_back(&self, id: TrackId) -> bool {
        self.suggests()
            && self.manual.is_empty()
            && self.suggestions.pending.is_none()
            && self.suggestions.given.contains(&id)
    }

    /// These tracks are all that can be suggested, whatever was asked for.
    #[cfg(test)]
    pub fn stock_suggestions(&mut self, tracks: &[TrackId]) {
        self.suggestions.reserve.tracks = tracks.to_vec();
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

    /// Places a suggestion if one is due, `tracks` being all there is in reserve.
    fn suggest(q: &mut Queue, every: u32, tracks: std::ops::Range<u64>) -> bool {
        q.stock_suggestions(&ids(tracks));
        q.suggest(every, |_| true, &mut rng())
    }

    fn shuffled(source: Option<PlaySource>) -> Queue {
        let mut q = Queue::default();
        q.set_suggests(true);
        q.set_shuffle(true, &mut rng());
        q.set_context(ids(0..8), 0, source, &mut rng());
        q
    }

    fn in_order(source: Option<PlaySource>) -> Queue {
        let mut q = Queue::default();
        q.set_suggests(true);
        q.set_context(ids(0..8), 0, source, &mut rng());
        q
    }

    fn album() -> PlaySource {
        PlaySource::Album {
            id: 1,
            title: "Blue".into(),
        }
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
        assert!(suggest(&mut q, EVERY, 100..101));
        (q, order)
    }

    /// The same list started again shuffled (#455): what follows the first track is drawn for
    /// that order only, where the last track of the list is not the last one played.
    #[test]
    fn a_list_started_again_shuffled_keeps_its_suggestion() {
        let playlist = || {
            Some(PlaySource::Playlist {
                uuid: "abc".into(),
                title: "Road".into(),
            })
        };
        let start = |shuffled, on| {
            let mut q = in_order(playlist());
            q.advance();
            q.advance();
            q.set_shuffle(shuffled, &mut rng());
            assert!(suggest(&mut q, EVERY, 100..101));
            q.set_context_shuffled(ids(0..8), 7, playlist(), Some(on), &mut rng());
            assert_eq!(q.shuffle(), on);
            q
        };
        let q = start(false, true);
        assert_eq!(q.suggestion(), Some(TrackId(100)));
        assert_eq!(q.current(), Some(TrackId(7)));
        assert_eq!(q.play_order(100).len(), 9, "the list and its suggestion");
        // In order, nothing follows the last track.
        assert_eq!(start(true, false).suggestion(), None);
    }

    /// An album takes suggestions once shuffled, counted from the track that starts.
    #[test]
    fn an_album_started_shuffled_counts_from_its_first_track() {
        let mut q = in_order(Some(album()));
        q.advance();
        q.advance();
        q.set_context_shuffled(ids(0..8), 0, Some(album()), Some(true), &mut rng());
        assert!(!q.wants_suggestion(EVERY));
        q.advance();
        assert!(!q.wants_suggestion(EVERY));
        q.advance();
        assert!(q.wants_suggestion(EVERY));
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
        assert!(!suggest(&mut q, EVERY, 0..8), "in the list");
        assert!(q.suggestion_reserve().is_empty(), "of no use for this list");
        assert!(!suggest(&mut q, EVERY, 0..0));
        assert!(suggest(&mut q, EVERY, 0..101));
        assert!(q.suggestion().unwrap().0 >= 8);
    }

    /// Blocked or filtered since they were offered.
    #[test]
    fn a_track_no_longer_allowed_is_not_suggested() {
        let (mut q, _) = due();
        q.stock_suggestions(&ids(100..103));
        assert!(!q.suggest(EVERY, |_| false, &mut rng()));
        assert!(q.suggestion_reserve().is_empty());
        q.stock_suggestions(&ids(100..103));
        assert!(q.suggest(EVERY, |id| id == TrackId(102), &mut rng()));
        assert_eq!(q.suggestion(), Some(TrackId(102)));
    }

    #[test]
    fn the_same_track_is_never_suggested_twice() {
        let (mut q, _) = pending();
        assert!(q.remove_suggestion(TrackId(100)));
        for _ in 0..3 {
            q.advance();
        }
        assert!(q.wants_suggestion(EVERY));
        assert!(!suggest(&mut q, EVERY, 100..101));
        assert!(suggest(&mut q, EVERY, 100..102));
        assert_eq!(q.suggestion(), Some(TrackId(101)));
    }

    #[test]
    fn a_track_heard_recently_is_not_suggested() {
        let mut q = Queue::default();
        q.set_suggests(true);
        q.set_context(ids(100..101), 0, None, &mut rng());
        q.set_context(ids(0..8), 0, None, &mut rng());
        q.advance();
        q.advance();
        assert!(!suggest(&mut q, EVERY, 100..101));
        assert!(suggest(&mut q, EVERY, 101..102));
    }

    #[test]
    fn it_is_drawn_among_the_closest_tracks() {
        let mut drawn = HashSet::new();
        for n in 0..200 {
            let (mut q, _) = due();
            q.stock_suggestions(&ids(100..200));
            assert!(q.suggest(EVERY, |_| true, &mut StdRng::seed_from_u64(n)));
            assert_eq!(q.suggestion_reserve().len(), 99);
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
    }

    fn mix() -> PlaySource {
        PlaySource::Mix {
            id: "a".into(),
            title: "Mix".into(),
        }
    }

    fn radio() -> PlaySource {
        PlaySource::Radio {
            seed: RadioSeed::Track,
            id: 1,
            title: "Radio".into(),
        }
    }

    /// A mix, a radio and an album in order start without suggestions, whatever the general choice,
    /// and turning them on there changes nothing elsewhere (#475).
    #[test]
    fn some_lists_have_a_choice_of_their_own() {
        for (source, only) in [
            (mix(), SuggestionsFor::Mix),
            (radio(), SuggestionsFor::Radio),
            (album(), SuggestionsFor::Album),
        ] {
            for general in [false, true] {
                let mut q = Queue::default();
                q.set_suggests(general);
                q.set_context(ids(0..8), 0, Some(source.clone()), &mut rng());
                assert_eq!(q.suggestions_only_for(), Some(only));
                assert!(!q.suggests(), "{only:?}, {general}");
                assert_eq!(q.ask_for_suggestions(EVERY, true), None);
                q.advance();
                q.advance();
                assert!(!q.wants_suggestion(EVERY));

                q.set_suggests(true);
                assert!(suggest(&mut q, EVERY, 100..101));
                // The same list from another track, shuffled or not: still its choice.
                q.set_context(ids(0..8), 1, Some(source.clone()), &mut rng());
                for shuffle in [true, false] {
                    q.set_shuffle(shuffle, &mut rng());
                    assert!(q.suggests());
                    assert_eq!(q.suggestions_only_for(), Some(only));
                    assert_eq!(q.suggestion(), Some(TrackId(100)));
                }

                // Any other list, of the same kind or not, starts from the general choice.
                let mut next = q.clone();
                next.set_context(ids(20..28), 0, None, &mut rng());
                assert_eq!(next.suggestions_only_for(), None);
                assert_eq!(next.suggests(), general);
                next.set_context(ids(0..8), 0, Some(source.clone()), &mut rng());
                assert!(!next.suggests(), "chosen again each time");
                assert!(q.clear_upcoming());
                assert_eq!(q.suggests(), general);
                assert_eq!(q.suggests_here, None);
            }
        }
    }

    /// Turned off on a shuffled album that was given its own choice: the general one is not
    /// touched, nor does it come back with shuffle.
    #[test]
    fn an_album_keeps_its_choice_when_shuffle_changes() {
        let mut q = in_order(Some(album()));
        q.set_suggests(true);
        q.set_suggests(false);
        q.set_shuffle(true, &mut rng());
        assert!(!q.suggests());
        assert_eq!(q.suggestions_only_for(), Some(SuggestionsFor::Album));
        q.set_context(ids(20..28), 0, None, &mut rng());
        assert!(q.suggests());

        // Shuffled from the start, it is a list like any other: the choice is the general one.
        let mut q = shuffled(Some(album()));
        assert_eq!(q.suggestions_only_for(), None);
        q.set_suggests(false);
        q.set_context(ids(20..28), 0, None, &mut rng());
        assert!(!q.suggests());
    }

    #[test]
    fn a_suggestion_knows_the_list_it_was_made_for() {
        let mut q = in_order(Some(album()));
        q.set_suggests(true);
        q.advance();
        q.advance();
        assert!(suggest(&mut q, EVERY, 100..101));
        assert_eq!(q.suggested_from(), None, "a track of the album plays");
        q.advance();
        assert_eq!(q.suggested_from(), Some(&album()));
        assert_eq!(q.source(), None);

        // Another list starts, and Previous goes back to it: not suggested for that one.
        q.set_context(ids(20..28), 0, Some(mix()), &mut rng());
        assert_eq!(q.previous(), Some(TrackId(100)));
        assert!(q.suggestion_playing());
        assert_eq!(q.suggested_from(), None);
    }

    /// #438: shuffle no longer matters, except on an album, whose tracks follow each other.
    #[test]
    fn a_list_played_in_order_gets_some_unless_it_is_an_album() {
        let playlist = PlaySource::Playlist {
            uuid: "abc".into(),
            title: "Road".into(),
        };
        for source in [None, Some(playlist)] {
            let mut q = in_order(source);
            assert!(q.suggests());
            q.advance();
            q.advance();
            assert!(suggest(&mut q, EVERY, 100..101));
            assert_eq!(drain(&mut q)[..2], [100, 3]);
        }

        let mut q = in_order(Some(album()));
        q.advance();
        q.advance();
        assert!(!q.suggests());
        assert!(!suggest(&mut q, EVERY, 100..101));
        assert_eq!(q.ask_for_suggestions(EVERY, true), None);
        // Shuffled, it is a list like any other, and the count starts there.
        q.set_shuffle(true, &mut rng());
        assert!(q.suggests());
        assert!(!q.wants_suggestion(EVERY));
        assert!(suggest(&mut q, 1, 100..101));
        q.set_shuffle(false, &mut rng());
        assert_eq!(q.suggestion(), None);
        q.set_context(ids(20..28), 0, None, &mut rng());
        assert!(q.suggests(), "for the next list");
    }

    #[test]
    fn shuffle_changes_nothing_to_them() {
        let (mut q, _) = pending();
        for on in [false, true] {
            q.set_shuffle(on, &mut rng());
            assert_eq!(q.suggestion(), Some(TrackId(100)));
        }
        let (mut q, _) = due();
        q.set_shuffle(false, &mut rng());
        assert!(q.wants_suggestion(EVERY));

        // Last track of the list once back in order: nothing follows the suggestion.
        let mut q = shuffled(None);
        while q.current() != Some(TrackId(7)) {
            q.advance();
        }
        if q.next_pos().is_some() {
            assert!(suggest(&mut q, 1, 100..101));
        }
        q.set_shuffle(false, &mut rng());
        assert_eq!(q.suggestion(), None);
    }

    /// Tracks picked one after the other in the same list (#437).
    #[test]
    fn the_same_list_started_again_keeps_the_count() {
        let playlist = |title: &str| {
            Some(PlaySource::Playlist {
                uuid: title.into(),
                title: title.into(),
            })
        };
        let mut q = in_order(playlist("a"));
        assert!(q.ask_for_suggestions(EVERY, false).is_some());
        q.set_context(ids(0..8), 5, playlist("a"), &mut rng());
        assert_eq!(q.ask_for_suggestions(EVERY, false), None, "asked already");
        q.set_context(ids(0..8), 2, playlist("a"), &mut rng());
        assert!(suggest(&mut q, EVERY, 100..102));
        let pending = q.suggestion();
        // It waits for the end of the track picked.
        q.set_context(ids(0..8), 1, playlist("a"), &mut rng());
        assert_eq!(q.suggestion(), pending);
        assert_eq!(q.suggestion_reserve().len(), 1);
        // Added to the playlist since, or picked last: it goes away.
        let mut last = q.clone();
        last.set_context(ids(0..8), 7, playlist("a"), &mut rng());
        assert_eq!(last.suggestion(), None);
        q.set_context(ids(0..102), 1, playlist("a"), &mut rng());
        assert_eq!(q.suggestion(), None);

        // Another list, or one without a name: nothing is kept.
        for source in [playlist("b"), None] {
            q.set_context(ids(0..8), 0, source, &mut rng());
            assert!(q.suggestion_reserve().is_empty());
            assert_eq!(q.suggestions, Suggestions::new_list());
            q.stock_suggestions(&ids(100..101));
        }
        q.set_context(ids(0..8), 1, None, &mut rng());
        assert!(q.suggestion_reserve().is_empty());
    }

    fn offered(tracks: std::ops::Range<u64>, radio: bool) -> Offered {
        Offered {
            tracks: ids(tracks),
            radio,
        }
    }

    /// Next track of the list, with what is asked during it: before, then after it was heard for
    /// a while.
    fn next_asks(q: &mut Queue, every: u32) -> [bool; 2] {
        q.advance();
        [false, true].map(|heard| q.ask_for_suggestions(every, heard).is_some())
    }

    #[test]
    fn a_playlist_is_asked_about_once() {
        let playlist = PlaySource::Playlist {
            uuid: "abc".into(),
            title: "Road".into(),
        };
        let mut q = in_order(Some(playlist));
        let wanted = |seed, playlist: Option<&str>| {
            Some(Wanted {
                seed: TrackId(seed),
                playlist: playlist.map(str::to_owned),
            })
        };
        // As soon as the list starts, long before one is due.
        assert_eq!(q.ask_for_suggestions(EVERY, false), wanted(0, Some("abc")));
        assert_eq!(q.ask_for_suggestions(EVERY, true), None, "once per track");
        assert!(!q.offer_suggestions(TrackId(9), offered(100..102, false)));
        assert!(q.offer_suggestions(TrackId(0), offered(100..102, false)));
        assert_eq!(next_asks(&mut q, EVERY), [false; 2]);
        assert_eq!(next_asks(&mut q, EVERY), [false; 2]);
        assert!(q.suggest(EVERY, |_| true, &mut rng()));
        for _ in 0..3 {
            q.advance();
        }
        assert_eq!(next_asks(&mut q, EVERY), [false; 2], "one left");
        assert!(q.suggest(EVERY, |_| true, &mut rng()));
        assert!(q.suggestion_reserve().is_empty());

        // Nothing left: the next track asks, but not when it is skipped.
        q.advance();
        q.set_repeat(Repeat::All);
        q.advance();
        assert_eq!(q.ask_for_suggestions(EVERY, false), None);
        let seed = q.current().unwrap();
        assert_eq!(
            q.ask_for_suggestions(EVERY, true),
            wanted(seed.0, Some("abc"))
        );
        // The playlist had none left, its radio answered: it is not asked again.
        assert!(q.offer_suggestions(seed, offered(110..111, true)));
        q.stock_suggestions(&[]);
        q.advance();
        let seed = q.current().unwrap();
        assert_eq!(q.ask_for_suggestions(EVERY, true), wanted(seed.0, None));
    }

    /// The radio is that of one track: asked again when the next suggestion is close, so that it
    /// goes with what plays then. Once per suggestion.
    #[test]
    fn a_radio_is_asked_again_before_each_suggestion() {
        let mut q = in_order(None);
        q.set_repeat(Repeat::All);
        assert!(q.ask_for_suggestions(EVERY, false).is_some());
        assert!(q.offer_suggestions(TrackId(0), offered(100..150, true)));
        for round in 0..3 {
            assert_eq!(next_asks(&mut q, EVERY), [false, true], "round {round}");
            // No answer: the tracks of the one before are still there.
            assert!(!q.offer_suggestions(q.current().unwrap(), offered(0..0, true)));
            q.advance();
            assert!(q.suggest(EVERY, |_| true, &mut rng()));
            assert_eq!(q.ask_for_suggestions(EVERY, true), None);
            assert_eq!(next_asks(&mut q, EVERY), [false; 2], "the suggestion");
            assert_eq!(next_asks(&mut q, EVERY), [false; 2]);
        }
    }

    #[test]
    fn after_a_failure_a_later_track_asks_again() {
        let mut q = in_order(None);
        assert!(q.ask_for_suggestions(EVERY, false).is_some());
        assert_eq!(next_asks(&mut q, EVERY), [false, true]);
        assert_eq!(next_asks(&mut q, EVERY), [false, true]);
        // Turned off then on during a request, whose answer was dropped.
        q.set_suggests(false);
        assert_eq!(q.ask_for_suggestions(EVERY, true), None);
        q.set_suggests(true);
        assert!(q.ask_for_suggestions(EVERY, false).is_some());
    }

    /// Up to 0.7.0, suggestions only came with shuffle, and the choice was kept without it.
    #[test]
    fn a_choice_made_before_suggestions_had_their_button_needs_shuffle() {
        for shuffle in [false, true] {
            let mut q = in_order(None);
            q.set_shuffle(shuffle, &mut rng());
            let mut old = serde_json::to_value(&q).unwrap();
            old.as_object_mut().unwrap().remove("suggests_in_order");
            let mut old: Queue = serde_json::from_value(old).unwrap();
            assert!(old.sanitize_restored());
            assert_eq!(old.suggests(), shuffle);
            assert!(old.sanitize_restored());
            assert_eq!(old.suggests(), shuffle);

            // Kept from now on, even by a queue emptied for another account (#408).
            for q in [q.emptied(), q] {
                let json = serde_json::to_string(&q).unwrap();
                let mut new: Queue = serde_json::from_str(&json).unwrap();
                assert!(new.sanitize_restored());
                assert!(new.suggests());
            }
        }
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
        assert_eq!(q.current(), Some(TrackId(order[7])));
        assert!(suggest(&mut q, EVERY, 100..101));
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
        left(&|q| {
            q.set_context(ids(20..25), 0, Some(album()), &mut rng());
            q.set_shuffle(false, &mut rng());
        });
        left(&|q| assert!(!q.set_suggests(false)));
        left(&|q| assert!(q.clear_upcoming()));
        left(&|q| {
            q.set_context(ids(20..25), 0, Some(mix()), &mut rng());
        });
        let mut q = left(&|q| {
            q.set_context(ids(20..25), 0, None, &mut rng());
        });
        assert_eq!(q.advance(), Some(TrackId(20)), "then the track left");

        // And a new list discards it.
        let (mut q, _) = pending();
        q.advance();
        q.set_suggests(false);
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
        assert!(suggest(&mut q, EVERY, 100..101));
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
    fn a_change_of_list_forgets_it() {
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
        q.suggestions.since = EVERY;
        assert!(suggest(&mut q, EVERY, 101..102));
        q.pos = last;
        assert!(!q.at_end());
        q.drop_suggestion();
        assert!(q.at_end());
    }

    #[test]
    fn a_list_can_go_without_them() {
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
        let asks = |source| {
            let wanted = shuffled(source).ask_for_suggestions(EVERY, false);
            wanted.unwrap().playlist
        };
        assert_eq!(asks(Some(playlist)).as_deref(), Some("abc"));
        assert_eq!(asks(Some(album())), None);
        assert_eq!(asks(None), None);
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
            assert_eq!(q.current(), Some(TrackId(*id)));
            let one = 100 + n as u64;
            assert!(suggest(&mut q, 1, one..one + 1));
            assert_eq!(q.advance(), Some(TrackId(one)));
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
            assert!(suggest(&mut q, tracks_between, 101..102));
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
        assert!(!suggest(&mut q, EVERY + 1, 100..101));
        assert_eq!(q.suggestion_reserve(), [TrackId(100)], "kept for later");
        assert!(suggest(&mut q, EVERY, 100..101));
    }

    /// Automatic radio: its tracks are suggestions already, whatever list they follow and the
    /// choice made for it.
    #[test]
    fn a_radio_after_the_list_starts_without() {
        for source in [None, Some(album())] {
            let mut q = in_order(source);
            q.set_context(ids(0..1), 0, q.source.clone(), &mut rng());
            q.set_suggests(true);
            assert!(q.suggests());
            assert!(q.extend_with_radio(TrackId(0), &ids(20..28)));
            assert!(!q.suggests());
            assert_eq!(q.suggestions_only_for(), Some(SuggestionsFor::Radio));
            q.advance();
            assert!(!q.wants_suggestion(1));
            // Its own choice, like any radio.
            q.set_suggests(true);
            assert!(q.wants_suggestion(1));
        }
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

    /// The choice of an album is saved with it, and a version that does not know it plays the album
    /// without suggestions (#475).
    #[test]
    fn the_choice_of_a_list_is_saved_with_it() {
        let mut q = in_order(Some(album()));
        q.set_suggests(false);
        q.set_suggests(true);
        let written = serde_json::to_value(&q).unwrap();
        assert_eq!(written["suggests"], true, "the general choice");
        let mut back: Queue = serde_json::from_value(written.clone()).unwrap();
        assert!(back.sanitize_restored());
        assert_eq!(back, q);

        let mut older = written;
        older.as_object_mut().unwrap().remove("suggests_here");
        let mut older: Queue = serde_json::from_value(older).unwrap();
        assert!(older.sanitize_restored());
        assert!(!older.suggests());
        assert!(!q.emptied().suggests_here.is_some(), "another account");
    }

    #[test]
    fn it_is_saved_with_the_queue() {
        let (q, _) = pending();
        let mut stocked = q.clone();
        stocked.stock_suggestions(&ids(101..150));
        assert!(stocked.ask_for_suggestions(EVERY, true).is_some());
        // What is in reserve is asked for again instead.
        let json = serde_json::to_string(&stocked).unwrap();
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
        assert!(suggest(&mut q, EVERY, 1000..1001));
        assert_eq!(q.suggestions.given.len(), HISTORY_MAX);
        assert_eq!(q.suggestions.given.last(), Some(&TrackId(1000)));
    }
}
