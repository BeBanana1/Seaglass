//! Transport controls of the player: next, previous, pause, seek, Repeat One, volume and
//! cache size, applied to the engine when a track is loaded.

use super::actor::Player;
use super::queue::Repeat;
use super::report::now_ms;
use crate::engine::Op;
use crate::mpv::CacheSize;
use crate::tidal::models::TrackId;

/// Below this, Previous goes to the previous track rather than the start of this one.
const RESTART_THRESHOLD: f64 = 3.0;
/// Closer to its end than this, a track was heard whole.
const AT_END: f64 = 1.0;

impl Player {
    /// False if nothing follows.
    pub(super) async fn skip_next(&mut self) -> bool {
        let Some(id) = self.queue.advance() else {
            return false;
        };
        self.on_queue_changed().await;
        self.load_current(id, 0.0);
        true
    }

    /// The guests' vote may skip `id`: it still plays, and not in a blind test, whose rounds are not
    /// theirs to end (one may have started since the last vote, or be the host's alone).
    pub(super) fn may_skip(&self, id: TrackId) -> bool {
        self.blind.is_none() && self.state.track.as_ref().is_some_and(|t| t.id == id)
    }

    /// Next, for those who want to skip `id` and nothing else. False if it was not skipped.
    pub(super) async fn skip_track(&mut self, id: TrackId) -> bool {
        self.may_skip(id) && self.skip_next().await
    }

    /// Past 3 s: back to the start of the track; otherwise the previous track of the
    /// history. Either way playback resumes, even from a pause (#47).
    pub(super) async fn previous(&mut self) {
        match previous_action(self.state.time_pos, self.queue.has_previous()) {
            Previous::Restart => {
                self.seek(0.0).await;
                // Loads the track at 0 when it is not in the engine (restored, ended).
                self.set_paused(false).await;
            }
            Previous::Track => {
                if let Some(id) = self.queue.previous() {
                    self.on_queue_changed().await;
                    self.load_current(id, 0.0);
                }
            }
        }
    }

    /// After a restore, the track is not in the engine yet: it is loaded at the saved
    /// position. While a try after a lost connection is pending, the button shows Pause:
    /// it cancels the try (#238). While the track is being resolved, it shows Pause too: it
    /// cancels the load (#269). While the automatic radio is awaited, it shows Play as soon as
    /// the engine says it is idle: the last track plays again (#289).
    pub(super) async fn toggle_pause(&mut self) {
        if self.network.pending() {
            self.cancel_connection_retry().await;
        } else if self.loaded {
            self.engine_op(Op::TogglePause).await;
        } else if self.state.loading {
            self.cancel_load().await;
        } else if self.radio.is_waiting() && !self.state.idle {
            self.cancel_radio_wait().await;
        } else if let Some(id) = self.queue.current() {
            self.load_current(id, self.resume_position());
        }
    }

    /// Media keys: Play starts a restored track (or tries a lost connection again at once),
    /// Pause does nothing when nothing is loaded, except cancel a pending try or load, or the
    /// wait for the automatic radio (#455). Play while the track is being resolved leaves the
    /// resolution going (#269).
    pub(super) async fn set_paused(&mut self, paused: bool) {
        if self.network.pending() {
            if paused {
                self.cancel_connection_retry().await;
            } else if let Some(id) = self.queue.current() {
                // `loading` is set while the try waits: checked first, or Play would be
                // taken for one during a load and ignored (#289).
                self.load_current(id, self.state.time_pos);
            }
        } else if self.loaded {
            self.engine_op(Op::SetPaused(paused)).await;
        } else if self.state.loading {
            if paused {
                self.cancel_load().await;
            }
        } else if paused {
            if self.radio.is_waiting() {
                self.cancel_radio_wait().await;
            }
        } else if let Some(id) = self.queue.current() {
            self.load_current(id, self.resume_position());
        }
    }

    /// Where Play loads a track the engine does not have: its position, or its start once it was
    /// heard to the end (last track of the queue): there, it would end again at once.
    pub(super) fn resume_position(&self) -> f64 {
        let (position, duration) = (self.state.time_pos, self.state.duration);
        if self.state.ended || (duration > 0.0 && position > duration - AT_END) {
            0.0
        } else {
            position
        }
    }

    /// Pause while the current track is still being resolved (#269): the resolution stops
    /// rather than starting over, the previous track, still playing in the engine until then,
    /// stops too, and the track stays current at its start, paused: Play loads it.
    async fn cancel_load(&mut self) {
        self.load_req += 1;
        self.network.forget_episode();
        if let Some(h) = self.resolve_task.take() {
            h.abort();
        }
        if let Some(start) = self.pending_start.take() {
            self.state.time_pos = start;
        }
        self.note_buffering(false);
        self.state.loading = false;
        self.state.paused = true;
        self.persist_position = true;
        self.state_changed = true;
        self.interrupt_engine(true).await;
    }

    /// Pause while the automatic radio is awaited (#455): it will only extend the queue. Nothing
    /// plays anymore, but the engine is told: on Android it still means to (`playWhenReady`).
    async fn cancel_radio_wait(&mut self) {
        self.radio.stop_waiting();
        self.state.paused = true;
        self.state_changed = true;
        self.interrupt_engine(true).await;
    }

    /// Something plays here, or will without anyone asking: a track being resolved, a try after a
    /// lost connection, the automatic radio on its way (#455).
    pub(super) fn will_play(&self) -> bool {
        (self.loaded && !self.state.paused)
            || self.state.loading
            || self.network.pending()
            || self.radio.is_waiting()
    }

    /// `toggle_pause` would start playback rather than stop it.
    pub(super) fn toggle_plays(&self) -> bool {
        !self.will_play() || (self.radio.is_waiting() && self.state.idle)
    }

    /// Silences the engine at the current position, the track to be loaded there again: by a
    /// later try, or by Play (`paused`).
    pub(super) async fn interrupt_engine(&mut self, paused: bool) {
        if self.engine.is_ok() {
            let position = self.state.time_pos;
            self.engine_op(Op::Interrupt { paused, position }).await;
        }
    }

    pub(super) async fn seek(&mut self, secs: f64) {
        if !secs.is_finite() {
            return;
        }
        let mut secs = secs.max(0.0);
        if self.state.duration > 0.0 {
            secs = secs.min(self.state.duration);
        }
        self.network.forget_episode();
        if self.loaded && self.holds_seek() {
            self.pending_start = Some(secs);
            self.state.time_pos = secs;
            self.persist_position = true;
            self.state_changed = true;
        } else if self.loaded {
            self.seek_engine(secs).await;
        } else {
            self.state.time_pos = secs;
            // Otherwise Play would start the last track over (`resume_position`). Still nothing
            // plays: without `ended`, `paused` says it (`waits_for_play`, #404).
            if self.state.ended {
                self.state.ended = false;
                self.state.paused = true;
            }
            if self.state.loading {
                self.pending_start = Some(secs);
            }
            self.persist_position = true;
            self.state_changed = true;
        }
    }

    /// mpv refuses a seek until it has opened the file, or applies it to the one it replaces
    /// (#455): it waits for `Event::Loaded`. Media3 takes it while it opens.
    fn holds_seek(&self) -> bool {
        !cfg!(mobile) && !self.file_open
    }

    /// Seeks in the loaded track.
    pub(super) async fn seek_engine(&mut self, secs: f64) {
        if self.engine_op(Op::Seek(secs)).await {
            self.log_seek(secs);
            self.listen.moved(secs, now_ms());
            self.state.time_pos = secs;
            self.persist_position = true;
            self.state_changed = true;
        }
    }

    /// Repeat One = the track loops in the engine (`loop-file=inf` with mpv), without a
    /// reload; lifted while the sleep timer targets the end of the track (gitea#85).
    pub(super) async fn apply_loop_file(&mut self) {
        if self.engine.is_err() {
            return;
        }
        let on = self.queue.repeat() == Repeat::One && !self.sleeps_at_end_of_track();
        self.engine_op(Op::LoopCurrent(on)).await;
    }

    pub(super) async fn on_volume_changed(&mut self) {
        self.persist_volume = true;
        self.note_device_profile();
        self.apply_volume().await;
    }

    /// Engine software volume (mpv: cubic curve, 100 = unity gain) and mute.
    pub(super) async fn apply_volume(&mut self) {
        if self.engine.is_err() {
            return;
        }
        let v = self.state.volume;
        self.engine_op(Op::Volume {
            level: v.level,
            muted: v.muted,
        })
        .await;
    }

    /// New cache size: mpv also applies it to the demuxer already open, without a reload,
    /// as soon as playback consumes packets (checked by the test
    /// `mpv::cache::tests::live_cache_resize`). Without mpv, it is used at the next launch
    /// (read from the settings).
    pub(super) async fn apply_cache_size(&mut self, size: CacheSize) {
        if self.engine.is_err() {
            return;
        }
        self.engine_op(Op::CacheSize(size)).await;
    }
}

/// What Previous does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Previous {
    /// Back to the start of the current track.
    Restart,
    /// The previous track of the history.
    Track,
}

fn previous_action(time_pos: f64, has_previous: bool) -> Previous {
    if time_pos > RESTART_THRESHOLD || !has_previous {
        Previous::Restart
    } else {
        Previous::Track
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_restarts_past_the_threshold_or_without_history() {
        assert_eq!(previous_action(3.5, true), Previous::Restart);
        assert_eq!(previous_action(120.0, true), Previous::Restart);
        assert_eq!(previous_action(0.0, false), Previous::Restart);
        assert_eq!(previous_action(2.0, false), Previous::Restart);
    }

    #[test]
    fn previous_goes_back_a_track_under_the_threshold() {
        assert_eq!(previous_action(0.0, true), Previous::Track);
        assert_eq!(previous_action(RESTART_THRESHOLD, true), Previous::Track);
    }
}
