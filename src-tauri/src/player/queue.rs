//! Queue: pure logic, with no mpv or network.
//!
//! - `context`: tracks of the original album / playlist / search;
//!   `order`: play order (indices into `context`); `pos`: cursor in `order`.
//! - `manual`: manual queue, takes priority over the context; Previous also puts back at
//!   its head the track left when the cursor cannot bring it back (see `Entry`).
//! - `suggestions`: tracks from outside the context mixed into it (`queue/suggest.rs`).
//! - `history`: previous tracks, independent of shuffle.
//! - `Repeat::One` is handled by mpv (`loop-file=inf`): the queue ignores it.

use std::collections::{HashSet, VecDeque};

use rand::Rng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use super::source::PlaySource;
use crate::tidal::models::TrackId;
use entry::{Entry, Origin};
use suggest::Suggestions;

const HISTORY_MAX: usize = 500;
/// Most tracks in the manual queue: as many as one command can add (`commands/player.rs`).
pub const MANUAL_MAX: usize = 10_000;
/// Recent history tracks kept out of an automatic radio (gitea#78).
const RADIO_RECENT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// Part of the queue shown by the UI (`QueueView`), for "Play from the queue" (gitea#167).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum QueuePart {
    /// `QueueView::manual`: the manual queue.
    Manual,
    /// `QueueView::upcoming`: the pending suggestion, then the rest of the context
    /// (`upcoming_context`).
    Upcoming,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Queue {
    context: Vec<TrackId>,
    order: Vec<usize>,
    pos: usize,
    manual: VecDeque<Entry>,
    history: Vec<Entry>,
    current: Option<Entry>,
    repeat: Repeat,
    shuffle: bool,
    /// Suggested tracks are mixed into the list, a choice made from the player (#390) that
    /// outlives it. Up to 0.7.0, which reads this field as well, only while shuffling.
    #[serde(default)]
    suggests: bool,
    /// Written along with `suggests` since #438, where shuffle no longer matters
    /// (`migrate_suggests`).
    #[serde(default)]
    suggests_in_order: bool,
    /// The choice made for the album, mix or radio that plays, and for it only (#475): it goes away
    /// with it. An older version ignores it, and plays the list without suggestions.
    #[serde(default)]
    suggests_here: Option<bool>,
    /// Track whose radio extends the exhausted queue (gitea#78); cleared by a new context.
    #[serde(default)]
    radio: Option<TrackId>,
    /// Where the context comes from (gitea#124); cleared with it.
    #[serde(default)]
    source: Option<PlaySource>,
    /// Suggested tracks mixed into the list (#379); start again with another one.
    #[serde(default)]
    suggestions: Suggestions,
}

impl Queue {
    pub fn current(&self) -> Option<TrackId> {
        self.current.map(|e| e.id)
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn has_previous(&self) -> bool {
        !self.history.is_empty()
    }

    /// Replaces the context and starts on `start`. The manual queue is kept, except the
    /// tracks recalled by Previous.
    pub fn set_context(
        &mut self,
        tracks: Vec<TrackId>,
        start: usize,
        source: Option<PlaySource>,
        rng: &mut impl Rng,
    ) -> Option<TrackId> {
        self.set_context_shuffled(tracks, start, source, None, rng)
    }

    /// Same, with shuffle turned on or off (`None`: as it was) before the play order is drawn:
    /// a pending suggestion is kept or dropped for that order only (#455).
    pub fn set_context_shuffled(
        &mut self,
        tracks: Vec<TrackId>,
        start: usize,
        source: Option<PlaySource>,
        shuffle: Option<bool>,
        rng: &mut impl Rng,
    ) -> Option<TrackId> {
        let id = *tracks.get(start)?;
        self.push_history();
        self.detach_history();
        self.radio = None;
        if source.is_some() && source == self.source {
            self.suggestions.same_list(&tracks);
        } else {
            self.suggestions = Suggestions::new_list();
            self.suggests_here = None;
        }
        self.source = source;
        if let Some(on) = shuffle {
            // An album may get suggestions once shuffled, counted from the track that starts here.
            self.change_shuffle(on);
        }
        self.order = (0..tracks.len()).collect();
        self.context = tracks;
        if self.shuffle {
            self.shuffle_around(start, rng);
        } else {
            self.pos = start;
        }
        self.drop_suggestion_past_the_end();
        // The tracks recalled by Previous belonged to the previous navigation.
        self.manual.retain(|e| e.queued_by_user());
        self.current = Some(Entry::from_context(id, start));
        Some(id)
    }

    /// On: Fisher-Yates over the other tracks, current track first.
    /// Off: original order, cursor put back on the current track.
    /// Suggestions go on the same way, except on an album without a choice of its own, which follows
    /// the general one only when shuffled.
    pub fn set_shuffle(&mut self, on: bool, rng: &mut impl Rng) {
        if on == self.shuffle {
            return;
        }
        self.change_shuffle(on);
        let Some(&head) = self.order.get(self.pos) else {
            return;
        };
        if on {
            self.shuffle_around(head, rng);
        } else {
            self.order = (0..self.context.len()).collect();
            self.pos = head;
        }
        self.drop_suggestion_past_the_end();
        self.drop_recalled_ahead();
    }

    /// Turns the choice itself on or off, the play order being drawn by the caller.
    fn change_shuffle(&mut self, on: bool) {
        let suggested = self.suggests();
        self.shuffle = on;
        if self.suggests() != suggested {
            self.suggestions.restart();
        }
    }

    /// Repeat All leads the cursor to every track of the context, those behind it included.
    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
        self.drop_suggestion_past_the_end();
        self.drop_recalled_ahead();
    }

    /// "Play next".
    #[cfg(test)]
    pub fn play_next(&mut self, id: TrackId) {
        self.enqueue(&[id], true);
    }

    /// "Add to queue".
    #[cfg(test)]
    pub fn add_to_queue(&mut self, id: TrackId) {
        self.enqueue(&[id], false);
    }

    /// Adds several tracks to the manual queue keeping their order (album, playlist): at
    /// the head with `next` ("Play next"), otherwise at the end ("Add to queue"). Stops at
    /// `MANUAL_MAX` (#350); returns how many were added.
    pub fn enqueue(&mut self, ids: &[TrackId], next: bool) -> usize {
        let room = MANUAL_MAX.saturating_sub(self.manual.len());
        let ids = &ids[..ids.len().min(room)];
        if next {
            // `push_front` track by track would reverse the order: start from the last one.
            for &id in ids.iter().rev() {
                self.manual.push_front(Entry::new(id, Origin::Manual));
            }
        } else {
            self.manual
                .extend(ids.iter().map(|&id| Entry::new(id, Origin::Manual)));
        }
        ids.len()
    }

    pub fn remove_manual(&mut self, index: usize) -> bool {
        self.manual.remove(index).is_some()
    }

    /// Removes from the manual queue one entry per given identifier, the first one found
    /// (Jam guests removing their additions, gitea#223). Returns the number removed.
    pub fn remove_manual_ids(&mut self, ids: &[TrackId]) -> usize {
        let mut removed = 0;
        for id in ids {
            if let Some(i) = self.manual.iter().position(|e| e.id == *id) {
                self.manual.remove(i);
                removed += 1;
            }
        }
        removed
    }

    /// Moves the manual queue entry `from` so that it ends at index `to` (drag and drop,
    /// Move up / Move down). Returns `false` if nothing changes.
    pub fn move_manual(&mut self, from: usize, to: usize) -> bool {
        let len = self.manual.len();
        if from == to || from >= len || to >= len {
            return false;
        }
        if let Some(entry) = self.manual.remove(from) {
            self.manual.insert(to, entry);
        }
        true
    }

    /// Empties the manual queue and the rest of the context, without touching the current
    /// track or the history. The current track is detached from the context: nothing follows
    /// it anymore, even in repeat All. Returns `false` if there was nothing to empty.
    pub fn clear_upcoming(&mut self) -> bool {
        if self.manual.is_empty() && self.peek_next().is_none() {
            return false;
        }
        self.manual.clear();
        self.context.clear();
        self.order.clear();
        self.pos = 0;
        self.radio = None;
        self.source = None;
        self.suggests_here = None;
        self.suggestions = Suggestions::default();
        self.detach_history();
        if let Some(cur) = &mut self.current
            && !cur.suggested()
        {
            cur.detach();
        }
        true
    }

    /// An empty queue, history included, with the same repeat and shuffle (#408).
    pub fn emptied(&self) -> Self {
        Self {
            repeat: self.repeat,
            shuffle: self.shuffle,
            suggests: self.suggests,
            suggests_in_order: self.suggests_in_order,
            ..Self::default()
        }
    }

    /// Track whose radio extends the queue, if there is one (UI separator).
    pub fn radio(&self) -> Option<TrackId> {
        self.radio
    }

    /// Source of the context, only if the current track comes from it (not a manual queue
    /// track, nor a history track whose context was replaced).
    pub fn source(&self) -> Option<&PlaySource> {
        self.current
            .filter(|c| c.in_context())
            .and(self.source.as_ref())
    }

    /// Source of the list the current track was suggested for (#476). `None` if it is not a
    /// suggestion, if the list has no source, or if it was suggested for an earlier list: the one
    /// that plays now has nothing to do with it.
    pub fn suggested_from(&self) -> Option<&PlaySource> {
        self.source.as_ref().filter(|_| self.suggested_here())
    }

    /// Starting track of the automatic radio when the current track comes from it (gitea#78, gitea#124).
    pub fn radio_playing(&self) -> Option<TrackId> {
        let cur = self.current.filter(|c| c.in_context())?;
        self.radio.filter(|&seed| seed != cur.id)
    }

    /// A radio may extend the queue: nothing follows the current track, without repeat
    /// (repeat All takes priority, repeat One is handled by mpv).
    pub fn wants_radio(&self) -> bool {
        self.repeat == Repeat::Off && self.current.is_some() && self.peek_next().is_none()
    }

    /// Extends an exhausted queue with the radio of `seed`, the current track (gitea#78).
    ///
    /// Refused if the current track changed or a next one already exists (queue changed
    /// during the request). The current track, recent history tracks and duplicates are
    /// discarded. The new context starts with the current track, cursor on it: Next moves
    /// to the first track of the radio.
    pub fn extend_with_radio(&mut self, seed: TrackId, tracks: &[TrackId]) -> bool {
        if self.current() != Some(seed) || !self.wants_radio() {
            return false;
        }
        let mut seen: HashSet<TrackId> = self
            .history
            .iter()
            .rev()
            .take(RADIO_RECENT)
            .map(|e| e.id)
            .collect();
        seen.insert(seed);
        let fresh: Vec<TrackId> = tracks
            .iter()
            .copied()
            .filter(|&id| seen.insert(id))
            .collect();
        if fresh.is_empty() {
            return false;
        }
        self.context = std::iter::once(seed).chain(fresh).collect();
        self.order = (0..self.context.len()).collect();
        self.pos = 0;
        self.radio = Some(seed);
        self.source = None;
        self.suggests_here = None;
        self.suggestions = Suggestions::new_list();
        self.detach_history();
        self.current = Some(Entry::from_context(seed, 0));
        true
    }

    /// Track that will naturally follow the current one (for the preload).
    pub fn peek_next(&self) -> Option<TrackId> {
        self.manual
            .front()
            .map(|e| e.id)
            .or(self.suggestions.pending)
            .or_else(|| self.next_pos().map(|p| self.context[self.order[p]]))
    }

    /// Nothing left to play after the current track without looping (repeat All) or radio:
    /// empty manual queue, no suggestion and cursor on the last track of the play order (sleep
    /// timer, gitea#436).
    pub fn at_end(&self) -> bool {
        self.manual.is_empty()
            && self.suggestions.pending.is_none()
            && self.pos + 1 >= self.order.len()
    }

    /// Moves to the next track; `None` at the end of the queue (the state stays unchanged).
    pub fn advance(&mut self) -> Option<TrackId> {
        if let Some(mut entry) = self.manual.pop_front() {
            self.push_history();
            // Context track recalled by Previous: the cursor did not move and still points
            // to it, unless the context changed since.
            let at_cursor = self.order.get(self.pos).copied();
            if entry.in_context() && !at_cursor.is_some_and(|i| self.is_track(entry, i)) {
                entry.detach();
            }
            if entry.in_context() {
                self.suggestions.track_started();
            }
            self.current = Some(entry);
            return Some(entry.id);
        }
        if let Some(id) = self.play_suggestion() {
            return Some(id);
        }
        let p = self.next_pos()?;
        self.push_history();
        self.pos = p;
        self.suggestions.track_started();
        let index = self.order[p];
        let id = self.context[index];
        self.current = Some(Entry::from_context(id, index));
        Some(id)
    }

    /// Plays the track `index` of the part `part` as the UI shows it (gitea#167), if it is still
    /// `id` (otherwise the queue changed since it was shown: `None`, nothing moves).
    ///
    /// - Manual queue: the tracks before it are removed, those after it stay.
    /// - Rest of the context: the cursor jumps to it, in the current play order (repeat
    ///   All included); the manual queue is kept and comes right after it, except a recalled
    ///   track that the cursor now leads to. The pending suggestion is its first track: it is
    ///   played, or skipped to reach another one.
    ///
    /// Skipped tracks do not go into the history; the track left does.
    pub fn jump_to(&mut self, part: QueuePart, index: usize, id: TrackId) -> Option<TrackId> {
        match part {
            QueuePart::Manual => {
                if self.manual.get(index)?.id != id {
                    return None;
                }
                self.manual.drain(..index);
                self.advance()
            }
            QueuePart::Upcoming => {
                let suggestion = self.suggestions.pending;
                if index == 0 && suggestion.is_some() {
                    return suggestion
                        .filter(|&s| s == id)
                        .and_then(|_| self.play_suggestion());
                }
                let p = self.upcoming_pos(index - usize::from(suggestion.is_some()))?;
                if self.context[self.order[p]] != id {
                    return None;
                }
                self.push_history();
                self.pos = p;
                if suggestion.is_some() {
                    self.suggestions.restart();
                } else {
                    self.suggestions.track_started();
                }
                self.current = Some(Entry::from_context(id, self.order[p]));
                self.drop_recalled_ahead();
                Some(id)
            }
        }
    }

    /// Position in `order` of the track `offset` of `upcoming_context`, suggestion left aside.
    fn upcoming_pos(&self, offset: usize) -> Option<usize> {
        let len = self.order.len();
        let p = self.pos.checked_add(1)?.checked_add(offset)?;
        if p < len {
            Some(p)
        } else if self.repeat == Repeat::All && p - len <= self.pos {
            Some(p - len)
        } else {
            None
        }
    }

    /// Goes back to the last track of the history.
    ///
    /// A context track moves the cursor back, so that Next returns to the track left.
    /// Otherwise, the track left is put back at the head of the manual queue: in its place if
    /// it came from the queue, recalled (discarded by a new context) if from elsewhere (gitea#166).
    /// A suggestion left is pending again when it can be (`takes_back`), and one gone back to
    /// leaves the cursor just before the track left, not in the manual queue (#379).
    /// A track recalled that way leaves the manual queue once the cursor leads to it again.
    pub fn previous(&mut self) -> Option<TrackId> {
        let mut entry = self.history.pop()?;
        if entry.in_context() {
            match self.order.iter().position(|&i| self.is_track(entry, i)) {
                Some(p) => self.pos = p,
                // Not in the context (queue saved before #384): replayed without moving the cursor.
                None => entry.detach(),
            }
        }
        if entry.suggested() {
            self.suggestions.back_to_one();
        } else if self.current.is_some_and(Entry::in_context) {
            self.suggestions.track_undone();
        }
        if let Some(cur) = self.current {
            if cur.suggested() && self.takes_back(cur.id) {
                self.suggestions.pending = Some(cur.id);
            } else if let Some(before) = self
                .pos_before()
                .filter(|_| cur.in_context() && entry.suggested())
            {
                self.pos = before;
            } else if !(cur.in_context() && entry.in_context()) {
                // Between two context tracks, the cursor is enough to return to the track left.
                self.manual.push_front(cur);
            }
        }
        self.current = Some(entry);
        self.drop_recalled_ahead();
        Some(entry.id)
    }

    /// Removes from the manual queue the context tracks recalled by Previous that the rest of the
    /// context holds: they would play twice (#382). To call whenever the cursor, the play order or
    /// the repeat mode changes.
    ///
    /// Those the cursor does not lead to stay, so that Next still returns to them. So does the one
    /// under the cursor while the current track comes from elsewhere: Next only reaches what
    /// follows it.
    fn drop_recalled_ahead(&mut self) {
        if !self.manual.iter().any(|e| e.in_context()) {
            return;
        }
        let on_cursor = self.current.is_some_and(Entry::in_context);
        let returned_to = self.order.get(self.pos).copied().filter(|_| !on_cursor);
        let mut manual = std::mem::take(&mut self.manual);
        manual.retain(|&e| {
            !e.in_context()
                || returned_to.is_some_and(|i| self.is_track(e, i))
                || !self.upcoming().any(|i| self.is_track(e, i))
        });
        self.manual = manual;
    }

    pub fn manual(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.manual.iter().map(|e| e.id)
    }

    /// What follows the manual queue: the pending suggestion, then the next tracks of the
    /// context (after the cursor, then the start if repeat All).
    pub fn upcoming_context(&self, limit: usize) -> Vec<TrackId> {
        let suggestion = self.suggestions.pending.into_iter();
        suggestion
            .chain(self.upcoming().map(|i| self.context[i]))
            .take(limit)
            .collect()
    }

    /// Indices in `context` of the tracks the cursor leads to, in play order; the pending
    /// suggestion has none.
    fn upcoming(&self) -> impl Iterator<Item = usize> + '_ {
        let wrapped = if self.repeat == Repeat::All {
            self.pos + 1
        } else {
            0
        };
        let after = self.order.iter().skip(self.pos + 1);
        after.chain(self.order.iter().take(wrapped)).copied()
    }

    /// Full play order (gitea#327): current track, manual queue, then the rest of the context,
    /// at most `limit` tracks.
    pub fn play_order(&self, limit: usize) -> Vec<TrackId> {
        let mut ids: Vec<TrackId> = self.current().into_iter().chain(self.manual()).collect();
        ids.truncate(limit);
        let rest = limit - ids.len();
        ids.extend(self.upcoming_context(rest));
        ids
    }

    /// Every referenced identifier (to persist their metadata).
    pub fn referenced_ids(&self) -> Vec<TrackId> {
        let mut ids: Vec<TrackId> = self.context.clone();
        ids.extend(self.manual.iter().map(|e| e.id));
        ids.extend(self.history.iter().map(|e| e.id));
        ids.extend(self.current.map(|e| e.id));
        ids.extend(self.suggestions.pending);
        ids.sort_unstable_by_key(|id| id.0);
        ids.dedup();
        ids
    }

    /// `entry`, a context track, is the one at `index` in `context`. Without its own index (queue
    /// saved before #384), any track with the same id matches.
    fn is_track(&self, entry: Entry, index: usize) -> bool {
        self.context[index] == entry.id && entry.index.is_none_or(|i| i == index)
    }

    /// The context is replaced or emptied: its tracks in the history no longer belong to the new
    /// one, even those it holds too (#384). Previous replays them without moving the cursor.
    fn detach_history(&mut self) {
        for entry in self.history.iter_mut().filter(|e| e.in_context()) {
            entry.detach();
        }
    }

    fn next_pos(&self) -> Option<usize> {
        if self.context.is_empty() {
            None
        } else if self.pos + 1 < self.order.len() {
            Some(self.pos + 1)
        } else if self.repeat == Repeat::All {
            Some(0)
        } else {
            None
        }
    }

    /// Position from which Next leads to the cursor.
    fn pos_before(&self) -> Option<usize> {
        self.pos.checked_sub(1).or_else(|| {
            (self.repeat == Repeat::All)
                .then(|| self.order.len().checked_sub(1))
                .flatten()
        })
    }

    fn shuffle_around(&mut self, head: usize, rng: &mut impl Rng) {
        let mut rest: Vec<usize> = (0..self.context.len()).filter(|&i| i != head).collect();
        // `SliceRandom::shuffle` is a Fisher-Yates.
        rest.shuffle(rng);
        self.order = std::iter::once(head).chain(rest).collect();
        self.pos = 0;
    }

    fn push_history(&mut self) {
        if let Some(cur) = self.current {
            self.history.push(cur);
            if self.history.len() > HISTORY_MAX {
                self.history.remove(0);
            }
        }
    }
}

mod check;
mod entry;
mod suggest;

pub use suggest::{Offered, SuggestionsFor, Wanted};

#[cfg(test)]
mod tests;
