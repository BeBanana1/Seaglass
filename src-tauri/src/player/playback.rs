//! Engine window of at most 2 entries: current track (0) + preloaded next one (1).
//!
//! Stream URLs are signed and expire: nothing further is ever loaded.

use super::actor::{Cmd, Opening, Player, Slot};
use super::command::Unresolved;
use super::network::EndKind;
use super::next_slot::{Advance, NextSlot, Removal};
use super::queue::Repeat;
use super::radio::QueueEnd;
use super::report::now_ms;
use super::settings::HiresUpgrade;
use super::upgrade;
use crate::engine::{End, Engine, Event, Op};
use crate::i18n::{tr, trf};
use crate::integrations::MediaInfo;
use crate::tidal::models::{AudioQuality, Stream, StreamSource, StreamUse, Track, TrackId};

/// The next track is preloaded when less than this is left on the current one.
const PRELOAD_BEFORE_END: f64 = 30.0;
/// Consecutive failures past which playback stops moving on.
const MAX_FAILURES: u32 = 3;

impl Player {
    /// Loads `id` as entry 0 (replaces the whole engine window) from `start`.
    pub(super) fn load_current(&mut self, id: TrackId, start: f64) {
        if let Err(e) = &self.engine {
            let message = e.clone();
            self.toast("error", message);
            return;
        }
        if self.retried != Some(id) {
            self.retried = None;
        }
        self.log_close();
        self.load_req += 1;
        self.preload_req += 1;
        if let Some(h) = self.resolve_task.take() {
            h.abort();
        }
        if let Some(h) = self.preload_task.take() {
            h.abort();
        }
        if let Some(h) = self.offer_task.take() {
            h.abort();
        }
        self.preloading = false;
        self.next.forget();
        // Something plays again: a radio on its way extends the queue without interrupting it.
        self.radio.stop_waiting();
        self.loaded = false;
        self.opening = Opening::Idle;
        self.file_open = false;
        self.network.on_load();
        self.note_buffering(false);
        self.pending_start = Some(start);
        self.state.loading = true;
        self.state.ended = false;
        let cached_track = self.tidal.cache.get(id);
        self.state.duration = cached_track.as_ref().map_or(0.0, |t| f64::from(t.duration));
        self.state.track = cached_track;
        self.state.stream = None;
        self.state.hires_offer = None;
        self.state.normalization = None;
        self.offer_req += 1;
        self.state.time_pos = start;
        self.state.cached = 0.0;
        self.resolve_task = Some(self.resolve(id, Slot::Current { start }, self.load_req));
    }

    /// Preloads the next track under 30 s from the end (except repeat One: `loop-file`, and
    /// the "End of track" sleep timer: nothing must follow gaplessly; blind test: each round
    /// is loaded alone, gitea#434). A failed preload waits a few seconds before the next try.
    pub(super) fn maybe_preload(&mut self) {
        let remaining = self.state.duration - self.state.time_pos;
        // Nothing loaded: the radio awaited arrived after a pause (#455), Play loads the track.
        if !self.loaded
            || self.next.is_loaded()
            || self.blind.is_some()
            || self.preloading
            || self.network.preload_waits()
            || self.state.duration <= 0.0
            || remaining >= PRELOAD_BEFORE_END
            || self.queue.repeat() == Repeat::One
            || self.sleeps_at_end_of_track()
        {
            return;
        }
        let Some(id) = self.queue.peek_next() else {
            // End of the queue: the radio, if enabled, is preloaded when it arrives.
            return self.maybe_request_radio();
        };
        self.preload_req += 1;
        self.preloading = true;
        if let Some(h) =
            self.preload_task
                .replace(self.resolve(id, Slot::Next(id), self.preload_req))
        {
            h.abort();
        }
    }

    /// Removes the preloaded track from the engine and cancels a preload in progress.
    pub(super) async fn invalidate_next(&mut self) {
        self.preload_req += 1;
        self.preloading = false;
        if let Some(h) = self.preload_task.take() {
            h.abort();
        }
        let removal = self.next.remove();
        if removal == Removal::Nothing {
            return;
        }
        self.engine_op(Op::RemoveNext).await;
        if removal == Removal::Started {
            // The engine plays it, and may never report the move now that it is alone in the
            // window (#289). Handled after the current command, which may load another track.
            let _ = self.events_tx.try_send(Event::Advanced);
        }
    }

    /// Resolves metadata and stream outside the actor, which stays responsive meanwhile.
    /// The stream may come from another hi-res edition (`upgrade::resolve_stream`): the queue
    /// and the display keep `id`. In "Ask" mode, only for an album whose offer was accepted.
    fn resolve(
        &self,
        id: TrackId,
        slot: Slot,
        request: u64,
    ) -> tauri::async_runtime::JoinHandle<()> {
        let (tidal, tx) = (self.tidal.clone(), self.tx.clone());
        let (mode, policy) = (self.hires_upgrade, self.quality);
        let accepted: Vec<u64> = self
            .hires_answers
            .iter()
            .filter_map(|(album, yes)| yes.then_some(*album))
            .collect();
        let current = matches!(slot, Slot::Current { .. });
        tauri::async_runtime::spawn(async move {
            let result = async {
                // On Android, reads the current network and battery (gitea#365).
                let quality = policy.current().await;
                // Without a possible hi-res edition (Android, "No" setting), the stream does
                // not depend on the metadata: both requests go out together (gitea#148).
                if quality != AudioQuality::HiResLossless || mode == HiresUpgrade::Off {
                    let use_ = if current {
                        StreamUse::Play
                    } else {
                        StreamUse::Preload
                    };
                    let (track, stream) =
                        tokio::join!(tidal.track(id), tidal.stream(id, quality, use_));
                    return Ok(Box::new((track?, stream?)));
                }
                let track = tidal.track(id).await?;
                let upgrade = match mode {
                    HiresUpgrade::Auto => true,
                    HiresUpgrade::Ask => accepted.contains(&track.album.id),
                    HiresUpgrade::Off => false,
                };
                let stream =
                    upgrade::resolve_stream(&tidal, &track, quality, upgrade, current).await?;
                Ok::<_, crate::tidal::TidalError>(Box::new((track, stream)))
            }
            .await
            .map_err(|e| Unresolved {
                network: e.is_network(),
                message: e.to_string(),
            });
            let _ = tx
                .send(Cmd::Resolved {
                    request,
                    slot,
                    result,
                })
                .await;
        })
    }

    pub(super) async fn on_resolved(
        &mut self,
        request: u64,
        slot: Slot,
        result: Result<Box<(Track, Stream)>, Unresolved>,
    ) {
        match slot {
            Slot::Current { start } if request == self.load_req => {
                self.resolve_task = None;
                self.state.loading = false;
                let start = self.pending_start.take().unwrap_or(start);
                let (track, stream) = match result {
                    Ok(resolved) => *resolved,
                    Err(e) if e.network && self.blind.is_none() => {
                        return self.on_connection_lost(&e.message).await;
                    }
                    Err(e) => return self.on_track_failed(e.message).await,
                };
                let url = match self.stream_url(&track, &stream) {
                    Ok(url) => url,
                    Err(message) => return self.on_track_failed(message).await,
                };
                log_stream("playing", &track, &stream);
                // Normalization gain as a file option (gitea#82): it does not touch the track
                // preloaded afterwards.
                let gain = self.normalizer.loaded(stream.gain);
                self.state.normalization = gain;
                let filters = self.current_filters(gain);
                let Some(entry_id) = self
                    .engine_op_reply(Op::Play {
                        url,
                        start,
                        filters,
                    })
                    .await
                else {
                    self.loaded = false;
                    self.opening = Opening::Idle;
                    self.state.paused = true;
                    return;
                };
                self.loaded = true;
                self.opening = Opening::Waiting(entry_id);
                self.opening_pause = None;
                self.file_open = false;
                self.log_loaded(stream.session, track.album.id, start);
                self.listen.moved(start, now_ms());
                // The engine emits nothing if it was not paused: the state is set here.
                self.state.paused = false;
                self.state.duration = f64::from(track.duration);
                self.state.track = Some(track);
                self.state.stream = Some(stream.format);
                self.maybe_offer_hires();
            }
            Slot::Next(id) if request == self.preload_req => {
                self.preload_task = None;
                self.preloading = false;
                match result {
                    Ok(resolved) => {
                        let (track, stream) = *resolved;
                        let url = match self.stream_url(&track, &stream) {
                            Ok(url) => url,
                            Err(message) => {
                                tracing::warn!("cannot preload {id}: {message}");
                                return self.network.preload_failed();
                            }
                        };
                        log_stream("preloading", &track, &stream);
                        let gain = self.normalizer.preloaded(stream.gain);
                        let filters = self.filters(gain);
                        // The notification must not give the answer of a blind test away.
                        let media = self.blind.is_none().then(|| MediaInfo::of(&track));
                        let op = Op::Preload {
                            url,
                            filters,
                            media,
                        };
                        if self.engine_op(op).await {
                            self.next = NextSlot::Loaded((track, stream.format, stream.session));
                        }
                    }
                    // Without a preload, the end of the track triggers a regular load.
                    Err(e) => {
                        tracing::warn!("cannot preload {id}: {}", e.message);
                        self.network.preload_failed();
                    }
                }
            }
            _ => {} // Resolution superseded by a newer one.
        }
    }

    /// The engine moved to the preloaded entry: the queue advances and the old entry is
    /// removed.
    pub(super) async fn on_advanced(&mut self) {
        let (track, format, session) = match self.next.advance() {
            Advance::To(next) => next,
            // Removed just as the engine moved to it (#289): playback goes on with the track the
            // queue wants, unless the end of the previous one already saw to it.
            Advance::Unwanted => {
                self.engine_op(Op::Stop).await;
                if self.loaded {
                    self.on_track_ended().await;
                }
                return;
            }
            Advance::Stale => return,
        };
        let advanced = self.queue.advance();
        self.mark_queue_dirty();
        self.engine_op(Op::DropPrevious).await;
        if advanced == Some(track.id) {
            // The engine may already report the next track's duration: the previous one ends
            // at its own.
            let previous = self
                .state
                .track
                .as_ref()
                .map_or(self.state.duration, |t| f64::from(t.duration));
            self.log_advanced(session, track.album.id, previous);
            self.retried = None;
            // The same track twice in a row is two listens, even if the first position of the
            // second comes late (#534).
            self.listen = Default::default();
            self.network.set_engine_duration(0.0);
            self.state.duration = f64::from(track.duration);
            self.state.track = Some(track);
            self.state.stream = Some(format);
            self.state.normalization = self.normalizer.advance();
            self.preview_after_advance().await;
            self.state.time_pos = 0.0;
            self.maybe_offer_hires();
        } else if let Some(id) = advanced {
            // Should not happen: any change to the queue removes entry 1.
            tracing::warn!("preloaded {} but the queue gives {id}", track.id);
            self.load_current(id, 0.0);
        }
    }

    pub(super) async fn on_end_file(&mut self, end: End) {
        // Still the replaced file's, whatever its end (#269, #455): the new one is being resolved,
        // or has not started yet. Both engines report the start of a file before its errors.
        if !self.loaded || self.is_opening() {
            return;
        }
        match end {
            // Stream cut by the network (#238): the engine played what it had. It comes before
            // the move to a preloaded track, while position and duration still hold.
            End::Eof if self.end_kind() == EndKind::Cut => {
                self.on_connection_lost("stream cut short").await
            }
            // Early again right after a try at the same place: the stream really ends there.
            End::Eof if self.end_kind() == EndKind::Short => {
                let message = tr(
                    "lecture impossible : le flux s'arrête avant la fin du morceau",
                    "cannot play: the stream ends before the end of the track",
                );
                self.on_track_failed(message.into()).await
            }
            // Natural end with nothing preloaded (no preload, or it failed).
            End::Eof if !self.next.is_loaded() => self.on_track_ended().await,
            End::Eof => {}
            // The chosen output device does not open: fallback, not a stream error.
            End::OutputFailed => {
                // Exclusive: no silent fallback to shared mode or another device.
                if self.state.exclusive {
                    self.on_exclusive_failed().await;
                } else if !self.on_output_init_failed().await {
                    let detail = tr(
                        "ouverture de la sortie audio impossible",
                        "audio output initialization failed",
                    );
                    self.on_playback_error(Some(detail.into())).await;
                }
            }
            // The engine gave up on the connection (Media3), or an error while a lost
            // connection is being retried: tried again at the same place (#238). Not while
            // paused: a try would start playback the user stopped.
            End::Network(error) | End::Error(error)
                if !self.state.paused && self.in_connection_loss() =>
            {
                let detail = error.unwrap_or_default();
                self.on_connection_lost(&detail).await
            }
            End::Network(error) if !self.state.paused && self.blind.is_none() => {
                let detail = error.unwrap_or_default();
                self.on_connection_lost(&detail).await
            }
            End::Error(error) | End::Network(error) => self.on_playback_error(error).await,
        }
    }

    /// The current track was played to its end and nothing follows it in the engine.
    async fn on_track_ended(&mut self) {
        self.log_ended();
        self.loaded = false;
        self.opening = Opening::Idle;
        if self.blind.is_some() {
            self.on_blind_track_ended().await;
        } else if self.sleeps_at_end_of_track() {
            self.sleep_after_track().await;
        } else if let Some(id) = self.queue.advance() {
            self.mark_queue_dirty();
            self.load_current(id, 0.0);
        } else {
            self.on_queue_end(QueueEnd::Heard);
        }
    }

    /// Engine error: a new URL once (expired signature?), then the next track.
    async fn on_playback_error(&mut self, error: Option<String>) {
        let Some(id) = self.queue.current() else {
            return;
        };
        let detail = error.unwrap_or_else(|| tr("erreur inconnue", "unknown error").into());
        if self.state.paused {
            tracing::warn!("playback error on {id} while paused ({detail})");
            self.loaded = false;
            self.opening = Opening::Idle;
            self.log_close();
            return;
        }
        if self.retried != Some(id) {
            tracing::warn!("playback error on {id} ({detail}), new URL");
            self.retried = Some(id);
            self.load_current(id, self.state.time_pos);
        } else {
            self.on_track_failed(trf!(
                "lecture impossible : {detail}",
                "cannot play: {detail}"
            ))
            .await;
        }
    }

    /// The current track cannot be played: toast, then the next track.
    async fn on_track_failed(&mut self, message: String) {
        self.log_close();
        self.toast_kind("error", Some("unplayable"), message);
        self.failures += 1;
        self.note_buffering(false);
        self.loaded = false;
        self.opening = Opening::Idle;
        if self.failures >= MAX_FAILURES {
            // Blind test (gitea#434): the game stops too, the earlier queue comes back.
            self.end_blind_test().await;
            self.failures = 0;
            self.toast_kind(
                "error",
                Some("stopped"),
                tr(
                    "trop d'échecs consécutifs, lecture arrêtée",
                    "too many consecutive failures, playback stopped",
                )
                .into(),
            );
            self.halt().await;
            return;
        }
        if self.blind_track_failed().await {
            return;
        }
        if let Some(id) = self.queue.advance() {
            self.mark_queue_dirty();
            self.load_current(id, 0.0);
        } else {
            // Nothing follows: without a stop, the engine would go on with the track played
            // before this one, which Pause no longer reaches (#289).
            self.stop_engine().await;
            self.on_queue_end(QueueEnd::Unplayable);
        }
    }

    /// Nothing can be played anymore: the engine stops and the current track stays, paused.
    /// Play tries it again.
    async fn halt(&mut self) {
        self.stop_engine().await;
        self.note_buffering(false);
        self.state.paused = true;
        self.state_changed = true;
    }

    async fn stop_engine(&mut self) {
        if self.engine.is_ok() {
            self.engine_op(Op::Stop).await;
        }
    }

    /// Address to give the engine, or why there is none.
    fn stream_url(&self, track: &Track, stream: &Stream) -> Result<String, String> {
        // Android: the MPD goes as a `data:` URL, without a local server.
        #[cfg(mobile)]
        if let StreamSource::Dash(mpd) = &stream.source {
            return Ok(crate::media3::data_url(mpd));
        }
        match (&stream.source, &self.server) {
            (StreamSource::Direct(url), _) => Ok(url.clone()),
            (StreamSource::Dash(mpd), Some(server)) => {
                Ok(server.publish(&track.id.to_string(), mpd.clone()))
            }
            (StreamSource::Dash(_), None) => Err(tr(
                "serveur de manifestes indisponible",
                "manifest server unavailable",
            )
            .into()),
        }
    }

    /// Sends an operation to the engine, returning its optional entry/play id on success; an
    /// error (missing engine included) becomes a toast.
    pub(super) async fn engine_op_reply(&mut self, op: Op) -> Option<Option<i64>> {
        let result = match &self.engine {
            Ok(engine) => engine.apply(op).await,
            Err(e) => Err(e.clone()),
        };
        match result {
            Ok(id) => Some(id),
            Err(e) => {
                self.toast("error", e);
                None
            }
        }
    }

    /// Sends an operation to the engine; an error (missing engine included) becomes a toast.
    pub(super) async fn engine_op(&mut self, op: Op) -> bool {
        self.engine_op_reply(op).await.is_some()
    }
}

fn log_stream(what: &str, track: &Track, stream: &Stream) {
    let f = &stream.format;
    tracing::info!(
        "{what} {} : {:?} {} {:?}/{:?}",
        track.id,
        f.quality,
        f.codec,
        f.bit_depth,
        f.sample_rate
    );
}
