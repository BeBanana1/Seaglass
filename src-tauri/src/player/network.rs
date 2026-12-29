//! Lost connection (#238): the current track is loaded again at the same position, with a
//! backoff, instead of moving on or counting as a failure.
//!
//! A loss is a resolution that failed on a network error, the engine's `End::Network`
//! (Media3), a stream cut short, a stall, or an engine error during an episode. mpv's curl
//! stream retries 5 times at once, then ends the file with an `eof` where its cache runs out;
//! a connection that stops answering leaves it buffering forever (measurements in
//! `docs/player.md`).

use std::time::{Duration, Instant};

use super::actor::{Cmd, Player};
use crate::i18n::tr;
use crate::tidal::models::TrackId;

/// Wait before each try of an episode: about 30 s in all, enough for Wi-Fi to come back.
const BACKOFF: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
];
/// An end of file further than this from the engine's duration is a cut.
const CUT_MARGIN: f64 = 5.0;
/// An `eof` with less progress than this since a try at the same place is a real end: the
/// file is shorter than its duration says, a new try would end there again.
const MIN_PROGRESS: f64 = 1.0;
/// Buffering this long while playing is a stall.
const STALL_AFTER: Duration = Duration::from_secs(10);
/// Playback past the last try after which a new loss starts a new episode.
const EPISODE_GAP: f64 = 10.0;
/// Wait before a failed preload is tried again (it was asked again at every position event).
const PRELOAD_RETRY: Duration = Duration::from_secs(5);

/// Tries made for the current loss.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Episode {
    track: TrackId,
    /// Position of the last try.
    position: f64,
    tries: usize,
}

impl Episode {
    /// The loss of `track` at `position` belongs to this episode.
    fn covers(&self, track: TrackId, position: f64) -> bool {
        self.track == track && position <= self.position + EPISODE_GAP
    }
}

#[derive(Default)]
pub(super) struct NetworkRetry {
    episode: Option<Episode>,
    /// Pending try (`Cmd::RetryConnection`).
    timer: Option<tauri::async_runtime::JoinHandle<()>>,
    /// Since when the engine buffers.
    buffering_since: Option<Instant>,
    /// Duration of the loaded file as the engine reports it, 0 if unknown. Not TIDAL's: a
    /// 30 s preview that ends at 30 s is not a cut.
    engine_duration: f64,
    /// No preload before this.
    preload_after: Option<Instant>,
}

impl NetworkRetry {
    pub(super) fn set_engine_duration(&mut self, duration: f64) {
        self.engine_duration = duration;
    }

    pub(super) fn note_buffering(&mut self, buffering: bool) {
        self.buffering_since = match (buffering, self.buffering_since) {
            (true, since) => since.or_else(|| Some(Instant::now())),
            (false, _) => None,
        };
    }

    /// A new file goes into the engine: what was measured on the old one no longer holds,
    /// and a pending try is dropped.
    pub(super) fn on_load(&mut self) {
        self.engine_duration = 0.0;
        self.buffering_since = None;
        if let Some(h) = self.timer.take() {
            h.abort();
        }
    }

    pub(super) fn preload_failed(&mut self) {
        self.preload_after = Some(Instant::now() + PRELOAD_RETRY);
    }

    pub(super) fn preload_waits(&self) -> bool {
        self.preload_after.is_some_and(|t| Instant::now() < t)
    }

    pub(super) fn pending(&self) -> bool {
        self.timer.is_some()
    }

    /// The user moved in the track, or Repeat One started it over: a later loss is not the
    /// same one, and an end before the last try's position is not "stuck" there (#269).
    pub(super) fn forget_episode(&mut self) {
        self.episode = None;
    }
}

/// What an end of file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EndKind {
    /// The end of the track.
    Natural,
    /// The network cut the stream: tried again at the same place.
    Cut,
    /// Early again right after a try at the same place: the stream ends there, the track
    /// fails (no listen credited, counts toward the failures).
    Short,
}

fn end_kind(position: f64, duration: f64, episode: Option<&Episode>, track: TrackId) -> EndKind {
    let early = duration > 0.0 && position + CUT_MARGIN < duration;
    // Around the place the last try started from, on either side: further back, playback
    // went back there (a seek, a loop), it is a new cut (#269).
    let stuck =
        episode.is_some_and(|e| e.track == track && (position - e.position).abs() < MIN_PROGRESS);
    match (early, stuck) {
        (false, _) => EndKind::Natural,
        (true, false) => EndKind::Cut,
        (true, true) => EndKind::Short,
    }
}

/// What a loss leads to.
#[derive(Debug, PartialEq)]
enum Step {
    /// A new try after `after`; `first` of its episode.
    Retry { after: Duration, first: bool },
    /// Every try failed: pause there.
    GiveUp,
}

fn step(episode: &mut Option<Episode>, track: TrackId, position: f64) -> Step {
    let current = episode.filter(|e| e.covers(track, position));
    let tries = current.map_or(0, |e| e.tries);
    match BACKOFF.get(tries) {
        Some(&after) => {
            *episode = Some(Episode {
                track,
                position,
                tries: tries + 1,
            });
            Step::Retry {
                after,
                first: current.is_none(),
            }
        }
        None => {
            *episode = None;
            Step::GiveUp
        }
    }
}

impl Player {
    /// What the `eof` that just came is (always natural in a blind test: each round is a
    /// clip).
    pub(super) fn end_kind(&self) -> EndKind {
        match (self.blind.is_some(), self.queue.current()) {
            (false, Some(id)) => end_kind(
                self.state.time_pos,
                self.network.engine_duration,
                self.network.episode.as_ref(),
                id,
            ),
            _ => EndKind::Natural,
        }
    }

    /// An engine error on the current track belongs to a loss being retried.
    pub(super) fn in_connection_loss(&self) -> bool {
        self.blind.is_none()
            && self.queue.current().is_some_and(|id| {
                self.network
                    .episode
                    .is_some_and(|e| e.covers(id, self.state.time_pos))
            })
    }

    /// The connection to the current track's stream was lost: the engine stops, the same
    /// track is tried again at the same position later, or playback pauses there.
    pub(super) async fn on_connection_lost(&mut self, why: &str) {
        let Some(id) = self.queue.current() else {
            return;
        };
        // A try is already scheduled: a late echo of the same loss.
        if self.network.pending() {
            return;
        }
        let position = self.state.time_pos;
        tracing::warn!("connection lost on {id} at {position:.1} s ({why})");
        // Not a finished play: neither the play log nor the scrobblers credit it.
        self.log_close();
        self.load_req += 1;
        self.preload_req += 1;
        if let Some(h) = self.resolve_task.take() {
            h.abort();
        }
        if let Some(h) = self.preload_task.take() {
            h.abort();
        }
        self.preloading = false;
        self.next.forget();
        self.loaded = false;
        self.opening = super::actor::Opening::Idle;
        self.pending_start = None;
        self.network.on_load();
        let step = step(&mut self.network.episode, id, position);
        // The preloaded track must not play in its place, a stalled connection is dropped.
        self.interrupt_engine(step == Step::GiveUp).await;
        self.state.time_pos = position;
        self.state.buffering = false;
        self.persist_position = true;
        match step {
            Step::Retry { after, first } => {
                if first {
                    self.toast(
                        "info",
                        tr(
                            "Connexion perdue, nouvelle tentative…",
                            "Connection lost, retrying…",
                        )
                        .into(),
                    );
                }
                self.state.loading = true;
                let (tx, request) = (self.tx.clone(), self.load_req);
                self.network.timer = Some(tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(after).await;
                    let _ = tx.send(Cmd::RetryConnection(request)).await;
                }));
            }
            Step::GiveUp => {
                self.state.loading = false;
                self.state.paused = true;
                self.toast(
                    "error",
                    tr(
                        "Connexion perdue : lecture en pause, Lecture pour reprendre",
                        "Connection lost: playback paused, press Play to resume",
                    )
                    .into(),
                );
            }
        }
    }

    /// Time for the pending try, unless something else was loaded since.
    pub(super) fn on_retry_connection(&mut self, request: u64) {
        let pending = self.network.timer.take().is_some();
        if request != self.load_req || !pending {
            return;
        }
        if let Some(id) = self.queue.current() {
            self.load_current(id, self.state.time_pos);
        }
    }

    /// Pause while a try is pending: no try, paused at that position, and the engine knows (#418).
    pub(super) async fn cancel_connection_retry(&mut self) {
        self.drop_connection_retry();
        self.interrupt_engine(true).await;
    }

    /// Same without a word to the engine, for a caller that stops it itself.
    pub(super) fn drop_connection_retry(&mut self) {
        self.network.on_load();
        self.network.episode = None;
        self.load_req += 1;
        self.state.loading = false;
        self.state.paused = true;
    }

    /// `check_stall` has something to watch: the engine buffers (desktop only, see below).
    pub(super) fn stall_watched(&self) -> bool {
        !cfg!(mobile) && self.network.buffering_since.is_some()
    }

    /// Loaded, playing and buffering for too long: the connection no longer answers (checked
    /// every second). Desktop only: mpv's curl stream has no read timeout, while Media3 times
    /// out, retries and reports `End::Network` itself, and a rebuffer on weak mobile data
    /// can take longer than this without being lost.
    pub(super) async fn check_stall(&mut self) {
        if cfg!(mobile) {
            return;
        }
        let stalled = self
            .network
            .buffering_since
            .is_some_and(|t| t.elapsed() >= STALL_AFTER);
        if stalled && self.loaded && !self.state.paused && self.blind.is_none() {
            self.on_connection_lost("stalled").await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: TrackId = TrackId(1);
    const B: TrackId = TrackId(2);

    #[test]
    fn an_early_eof_is_a_cut() {
        assert_eq!(end_kind(7.0, 20.0, None, A), EndKind::Cut);
        assert_eq!(end_kind(19.5, 20.0, None, A), EndKind::Natural);
        assert_eq!(
            end_kind(29.8, 30.0, None, A),
            EndKind::Natural,
            "preview stream ending at its own duration"
        );
        assert_eq!(
            end_kind(7.0, 0.0, None, A),
            EndKind::Natural,
            "duration unknown"
        );
    }

    #[test]
    fn an_early_eof_without_progress_after_a_try_is_short() {
        let e = Episode {
            track: A,
            position: 7.0,
            tries: 1,
        };
        assert_eq!(end_kind(7.5, 20.0, Some(&e), A), EndKind::Short);
        assert_eq!(end_kind(9.0, 20.0, Some(&e), A), EndKind::Cut);
        assert_eq!(
            end_kind(19.5, 20.0, Some(&e), A),
            EndKind::Natural,
            "played to the end after the try"
        );
        assert_eq!(
            end_kind(7.5, 20.0, Some(&e), B),
            EndKind::Cut,
            "another track"
        );
        assert_eq!(
            end_kind(3.0, 20.0, Some(&e), A),
            EndKind::Cut,
            "before the try's position: playback went back there"
        );
    }

    #[test]
    fn tries_back_off_then_give_up() {
        let mut episode = None;
        let mut waits = Vec::new();
        for i in 0..BACKOFF.len() {
            match step(&mut episode, A, 7.0) {
                Step::Retry { after, first } => {
                    assert_eq!(first, i == 0);
                    waits.push(after.as_secs());
                }
                Step::GiveUp => panic!("gave up after {i} tries"),
            }
        }
        assert_eq!(waits, [1, 2, 4, 8, 16]);
        assert_eq!(step(&mut episode, A, 7.0), Step::GiveUp);
        assert_eq!(episode, None, "Play starts a new episode");
        assert!(matches!(
            step(&mut episode, A, 7.0),
            Step::Retry { first: true, .. }
        ));
    }

    #[test]
    fn playback_or_another_track_starts_a_new_episode() {
        let mut episode = None;
        step(&mut episode, A, 7.0);
        step(&mut episode, A, 7.0);
        assert!(matches!(
            step(&mut episode, A, 12.0),
            Step::Retry { first: false, .. }
        ));
        assert!(matches!(
            step(&mut episode, A, 12.0 + EPISODE_GAP + 1.0),
            Step::Retry { first: true, after } if after == BACKOFF[0]
        ));
        assert!(matches!(
            step(&mut episode, B, 0.0),
            Step::Retry { first: true, .. }
        ));
    }

    #[test]
    fn buffering_is_timed_from_its_start() {
        let mut n = NetworkRetry::default();
        n.note_buffering(true);
        let since = n.buffering_since;
        n.note_buffering(true);
        assert_eq!(n.buffering_since, since);
        n.note_buffering(false);
        assert_eq!(n.buffering_since, None);
    }
}
