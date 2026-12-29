//! When a listen counts for the local history (gitea#202): Last.fm's rule, the track actually
//! played half its length or 4 minutes, and lasts more than 30 s. Time is accumulated from
//! the positions received from the engine: a jump forward does not count, neither does a
//! pause. Pure logic, the caller gives the time. Also says when to announce the start of a track to
//! ListenBrainz (gitea#431): once per listen, as soon as it plays.

use crate::tidal::models::TrackId;

/// Shorter tracks: never counted.
const MIN_DURATION: f64 = 30.0;
/// Absolute threshold, for long tracks.
const MAX_THRESHOLD: f64 = 240.0;
/// Gap between two positions that always counts as continuous playback. A longer one does if as
/// much time went by (#455), otherwise it is a jump: Android only sends the position every 5 s
/// with no visible activity (gitea#147), later still when the phone sleeps between two.
const MAX_STEP: f64 = 6.0;
/// What the position may gain on the clock, both being read a little late.
const CLOCK_MARGIN: f64 = 1.0;
/// How far before the place asked for playback may start again after a move.
const LANDING: f64 = 0.5;
/// Seconds after which a move that is not seen in the positions is forgotten.
const LOST_MOVE: f64 = 10.0;
/// Back to the start (repeat One, "Previous" after 3 s): new listen.
const RESTART_BELOW: f64 = 5.0;

#[derive(Debug, Default)]
pub struct ListenTracker {
    track: Option<TrackId>,
    last_pos: f64,
    /// When `last_pos` came, or playback was moved since, in ms.
    last_at: i64,
    /// Where playback was moved, until a position comes from there: those still on their way are
    /// from before.
    moved_to: Option<f64>,
    listened: f64,
    counted: bool,
    announced: bool,
}

impl ListenTracker {
    /// New position of the current track (`duration` in seconds, 0 if unknown) at `now`, in ms.
    /// Returns the track once per listen, when the threshold is crossed. The clock is the
    /// system's: it goes on while the phone sleeps, unlike `Instant`.
    pub fn on_position(
        &mut self,
        track: TrackId,
        duration: f64,
        pos: f64,
        now: i64,
    ) -> Option<TrackId> {
        if self.track != Some(track) {
            *self = Self {
                track: Some(track),
                last_pos: pos,
                last_at: now,
                ..Self::default()
            };
            return None;
        }
        let elapsed = now.saturating_sub(self.last_at) as f64 / 1000.0;
        let reach = elapsed + CLOCK_MARGIN;
        let heard = match self.moved_to {
            None => {
                self.last_at = now;
                let step = pos - self.last_pos;
                if step <= MAX_STEP.max(reach) {
                    step
                } else {
                    0.0
                }
            }
            // Counted from there, not from the place left (#461).
            Some(to) => {
                let landed = (-LANDING..=reach).contains(&(pos - to));
                if landed || elapsed > LOST_MOVE {
                    self.moved_to = None;
                    self.last_at = now;
                }
                if landed { pos - to } else { 0.0 }
            }
        };
        if pos < RESTART_BELOW && self.last_pos - pos > RESTART_BELOW {
            self.listened = 0.0;
            self.counted = false;
            self.announced = false;
        } else {
            self.listened += heard.max(0.0);
        }
        self.last_pos = pos;
        if self.counted || duration <= MIN_DURATION {
            return None;
        }
        if self.listened >= (duration / 2.0).min(MAX_THRESHOLD) {
            self.counted = true;
            return Some(track);
        }
        None
    }

    /// Playback was moved to `to`, or the track loaded again there: neither the time spent before
    /// that, paused for example, nor the wait until it plays makes the jump a listen.
    pub fn moved(&mut self, to: f64, now: i64) {
        self.moved_to = Some(to);
        self.last_at = now;
    }

    /// True once per listen of the current track (after `on_position`): it is playing, its
    /// start can be announced.
    pub fn announce(&mut self, track: TrackId) -> bool {
        if self.track != Some(track) || self.announced {
            return false;
        }
        self.announced = true;
        true
    }

    /// Time actually listened of the current track, in seconds.
    pub fn listened(&self) -> f64 {
        self.listened
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: TrackId = TrackId(1);

    /// Positions from 0 to `to` in steps of `step`, as time goes by; returns the number of
    /// listens counted.
    fn play(tracker: &mut ListenTracker, duration: f64, from: f64, to: f64, step: f64) -> usize {
        let mut counted = 0;
        let mut pos = from;
        while pos <= to {
            let now = tracker.last_at + (step * 1000.0) as i64;
            counted += usize::from(tracker.on_position(T, duration, pos, now).is_some());
            pos += step;
        }
        counted
    }

    #[test]
    fn half_of_the_track() {
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 200.0, 0.0, 99.0, 0.25), 0);
        assert_eq!(play(&mut tracker, 200.0, 99.25, 200.0, 0.25), 1);
    }

    #[test]
    fn four_minutes_for_long_tracks() {
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 1200.0, 0.0, 239.0, 1.0), 0);
        assert_eq!(play(&mut tracker, 1200.0, 240.0, 600.0, 1.0), 1);
    }

    #[test]
    fn short_tracks_and_seeks_do_not_count() {
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 30.0, 0.0, 30.0, 0.25), 0);
        let mut tracker = ListenTracker::default();
        tracker.on_position(T, 200.0, 0.0, 0);
        // Jump to the end: no listen.
        assert_eq!(play(&mut tracker, 200.0, 150.0, 199.0, 1.0), 0);
    }

    #[test]
    fn slow_position_updates_still_count() {
        // Android in the background: one position every 5 s.
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 200.0, 0.0, 200.0, 5.0), 1);
    }

    /// The phone sleeps between two positions (#455).
    #[test]
    fn late_position_updates_count_the_time_that_went_by() {
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 200.0, 0.0, 200.0, 40.0), 1);
    }

    /// Paused for a minute, moved 50 s ahead, then played again: nothing was heard (#455).
    #[test]
    fn a_jump_after_a_pause_does_not_count() {
        let mut tracker = ListenTracker::default();
        tracker.on_position(T, 100.0, 1.0, 0);
        tracker.moved(51.0, 60_000);
        assert_eq!(tracker.on_position(T, 100.0, 51.0, 60_200), None);
        assert_eq!(tracker.listened(), 0.0);
    }

    /// The network is slow to give the place asked for: the wait is not listening (#461).
    #[test]
    fn a_jump_that_takes_long_to_play_does_not_count() {
        let mut tracker = ListenTracker::default();
        tracker.on_position(T, 200.0, 1.0, 0);
        tracker.moved(51.0, 1_000);
        // Still on its way when playback was moved.
        tracker.on_position(T, 200.0, 1.5, 1_100);
        tracker.on_position(T, 200.0, 51.0, 61_000);
        assert_eq!(tracker.listened(), 0.0);
        tracker.on_position(T, 200.0, 53.0, 63_000);
        assert_eq!(tracker.listened(), 2.0);
    }

    /// Each jump is short enough to pass for playback (#461), the last one is still opening when
    /// the position of the one before comes.
    #[test]
    fn short_jumps_in_a_row_do_not_count() {
        let mut tracker = ListenTracker::default();
        tracker.on_position(T, 200.0, 10.0, 0);
        for i in 1..=20 {
            let to = 10.0 + f64::from(i) * 5.0;
            let now = i64::from(i) * 300;
            tracker.moved(to, now);
            tracker.on_position(T, 200.0, to - 4.9, now + 50);
            tracker.on_position(T, 200.0, to, now + 100);
        }
        assert!(tracker.listened() < 0.5, "{}", tracker.listened());
    }

    /// Back to the start, by a move or not: a new listen.
    #[test]
    fn a_move_back_to_the_start_counts_again() {
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 200.0, 0.0, 150.0, 1.0), 1);
        tracker.moved(0.0, tracker.last_at);
        assert_eq!(play(&mut tracker, 200.0, 0.0, 150.0, 1.0), 1);
    }

    /// A move the engine makes elsewhere does not stop the count.
    #[test]
    fn a_move_never_seen_is_forgotten() {
        let mut tracker = ListenTracker::default();
        tracker.on_position(T, 200.0, 0.0, 0);
        tracker.moved(150.0, 0);
        let counted = (1..=140)
            .filter_map(|s| tracker.on_position(T, 200.0, 20.0 + s as f64, s * 1000))
            .count();
        assert_eq!(counted, 1);
    }

    #[test]
    fn repeat_one_counts_again() {
        let mut tracker = ListenTracker::default();
        assert_eq!(play(&mut tracker, 100.0, 0.0, 100.0, 1.0), 1);
        assert_eq!(play(&mut tracker, 100.0, 0.0, 100.0, 1.0), 1);
    }

    #[test]
    fn announced_once_per_listen() {
        let mut tracker = ListenTracker::default();
        assert!(!tracker.announce(T));
        tracker.on_position(T, 100.0, 0.0, 0);
        assert!(tracker.announce(T));
        assert!(!tracker.announce(T));
        play(&mut tracker, 100.0, 1.0, 100.0, 1.0);
        assert!(!tracker.announce(T));
        // Repeat One: new listen, new announcement.
        tracker.on_position(T, 100.0, 0.0, 100_000);
        assert!(tracker.announce(T));
        assert!(!tracker.announce(TrackId(2)));
    }

    #[test]
    fn a_new_track_resets() {
        let mut tracker = ListenTracker::default();
        play(&mut tracker, 200.0, 0.0, 90.0, 1.0);
        assert_eq!(tracker.on_position(TrackId(2), 200.0, 0.0, 91_000), None);
        // The first track's listen does not carry over to the second.
        assert_eq!(tracker.on_position(TrackId(2), 200.0, 15.0, 106_000), None);
    }
}
