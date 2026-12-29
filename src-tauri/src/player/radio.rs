//! Automatic radio at the end of the queue (gitea#78, `PlaybackSettings::auto_radio` setting).
//!
//! Requested at preload time, when nothing follows the current track: the radio arrives
//! before the end of the track and its first track is preloaded like any other (gapless
//! kept). The queue logic is in `Queue::extend_with_radio`.

use super::actor::{Cmd, Player};
use crate::tidal::models::{RadioSeed, TrackId};

/// Why nothing plays anymore at the end of the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QueueEnd {
    /// The last track was heard.
    Heard,
    /// It could not be played (#289).
    Unplayable,
}

#[derive(Debug, Default)]
pub(super) struct AutoRadio {
    pub(super) enabled: bool,
    /// Counter against stale responses.
    req: u64,
    /// Track whose radio was already requested: a single request per track, even on failure,
    /// as long as the queue does not change (`Player::mark_queue_dirty` clears it).
    pub(super) asked: Option<TrackId>,
    pending: bool,
    /// Playback stopped at the end of the queue before the response: it resumes on the radio.
    waiting: Option<QueueEnd>,
}

impl AutoRadio {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    /// Playback stopped at the end of the queue and goes on by itself when the radio arrives.
    pub(super) fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Playback started again before the answer (#289), or was paused (#455): the radio will not
    /// start by itself.
    pub(super) fn stop_waiting(&mut self) {
        self.waiting = None;
    }
}

impl Player {
    /// Nothing follows the current track: requests its radio, outside the actor.
    pub(super) fn maybe_request_radio(&mut self) {
        let Some(seed) = self.queue.current() else {
            return;
        };
        if !self.radio.enabled || !self.queue.wants_radio() || self.radio.asked == Some(seed) {
            return;
        }
        self.radio.asked = Some(seed);
        self.radio.req += 1;
        self.radio.pending = true;
        let (tidal, tx, request) = (self.tidal.clone(), self.tx.clone(), self.radio.req);
        let handle = tauri::async_runtime::spawn(async move {
            let result = tidal
                .radio(RadioSeed::Track, seed.0)
                .await
                .map(|page| {
                    // The content filter (gitea#368) also applies to the automatic radio.
                    crate::content::filtered(page.tracks)
                        .into_iter()
                        .map(|t| t.id)
                        .collect()
                })
                .map_err(|e| e.to_string());
            let _ = tx
                .send(Cmd::RadioResolved {
                    request,
                    seed,
                    result,
                })
                .await;
        });
        if let Some(prev) = self.radio_task.replace(handle) {
            prev.abort();
        }
    }

    /// The radio on its way is not wanted anymore.
    pub(super) fn cancel_radio(&mut self) {
        self.radio.req += 1;
        self.radio.pending = false;
        self.radio.waiting = None;
        if let Some(task) = self.radio_task.take() {
            task.abort();
        }
    }

    /// End of the queue reached (last track finished or refused, nothing preloaded): playback
    /// goes on when the radio arrives, if it is on its way.
    pub(super) fn on_queue_end(&mut self, end: QueueEnd) {
        self.maybe_request_radio();
        if self.radio.pending {
            self.radio.waiting = Some(end);
            self.state.ended = false;
        } else {
            self.radio.waiting = None;
            self.queue_over(end);
        }
    }

    /// No radio comes: the queue is really over ("End" card, gitea#399). Playback that failed on
    /// its last track stays paused on it instead, and Play tries it again.
    fn queue_over(&mut self, end: QueueEnd) {
        match end {
            QueueEnd::Heard => self.state.ended = true,
            QueueEnd::Unplayable => {
                self.state.ended = false;
                self.state.paused = true;
            }
        }
        self.state_changed = true;
    }

    pub(super) async fn on_radio_resolved(
        &mut self,
        request: u64,
        seed: TrackId,
        result: Result<Vec<TrackId>, String>,
    ) {
        if request != self.radio.req {
            return;
        }
        self.radio.pending = false;
        let waiting = self.radio.waiting.take();
        let tracks = match result {
            Ok(tracks) => tracks,
            Err(e) => {
                tracing::warn!("radio for {seed} unavailable: {e}");
                // The queue was waiting for this radio: it stops there.
                if let Some(end) = waiting {
                    self.queue_over(end);
                }
                return;
            }
        };
        if !self.radio.enabled || !self.queue.extend_with_radio(seed, &tracks) {
            if let Some(end) = waiting {
                self.queue_over(end);
            }
            return;
        }
        tracing::info!("queue extended by the radio of {seed}");
        self.mark_queue_dirty();
        if waiting.is_some() {
            if let Some(id) = self.queue.advance() {
                self.load_current(id, 0.0);
            }
        } else {
            self.maybe_preload();
        }
    }
}
