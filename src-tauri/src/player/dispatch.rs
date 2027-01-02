//! Routing of the player actor: a command (`Cmd`) or an engine event (`Event`) to the
//! `Player` method that handles it.

use rand::Rng;

use super::actor::{Cmd, Opening, Player};
use super::blind;
use super::quality::QualityPolicy;
use super::queue::{MANUAL_MAX, Repeat};
use crate::engine::Event;
use crate::i18n::trf;
use crate::tidal::models::TrackId;

impl Player {
    pub(super) async fn handle_cmd(&mut self, cmd: Cmd) {
        self.note_claim(&cmd);
        let cmd = match self.blind_route(cmd).await {
            Some(cmd) => cmd,
            None => return,
        };
        match cmd {
            Cmd::PlayTracks {
                ids,
                start,
                shuffle,
                source,
            } => {
                let start = if shuffle == Some(true) && !ids.is_empty() {
                    self.rng.random_range(0..ids.len())
                } else {
                    start
                };
                let started =
                    self.queue
                        .set_context_shuffled(ids, start, source, shuffle, &mut self.rng);
                if let Some(id) = started {
                    self.on_queue_changed().await;
                    self.load_current(id, 0.0);
                }
            }
            Cmd::PlayNext(id) => {
                self.enqueue(&[id], true).await;
            }
            Cmd::AddToQueue(id) => {
                self.enqueue(&[id], false).await;
            }
            Cmd::Enqueue { ids, next } => {
                self.enqueue(&ids, next).await;
            }
            Cmd::RemoveFromQueue(index) => {
                let before = self.main_queue().clone();
                if self.main_queue_mut().remove_manual(index) {
                    self.on_queue_changed().await;
                    self.undo_queue = Some(before);
                }
            }
            Cmd::RemoveFromQueueIds(ids) => {
                if self.main_queue_mut().remove_manual_ids(&ids) > 0 {
                    self.on_queue_changed().await;
                }
            }
            Cmd::RemoveSuggestion(id) => {
                let before = self.main_queue().clone();
                if self.main_queue_mut().remove_suggestion(id) {
                    self.on_queue_changed().await;
                    self.undo_queue = Some(before);
                }
            }
            Cmd::MoveInQueue { from, to } => {
                // The preloaded track is always `peek_next`: reordering the middle of the
                // queue does not remove it from mpv (gapless intact, no new resolution).
                let next = self.main_queue().peek_next();
                if self.main_queue_mut().move_manual(from, to) {
                    if self.main_queue().peek_next() == next {
                        self.mark_queue_dirty();
                    } else {
                        self.on_queue_changed().await;
                    }
                }
            }
            Cmd::ClearQueue => {
                let before = self.main_queue().clone();
                if self.main_queue_mut().clear_upcoming() {
                    self.on_queue_changed().await;
                    self.undo_queue = Some(before);
                }
            }
            Cmd::ForgetAccount(reply) => {
                let done = move || {
                    let _ = reply.send(());
                };
                self.forget_account(done).await;
            }
            Cmd::RestoreQueue(reply) => {
                let restored = self.restore_queue().await;
                let _ = reply.send(restored);
            }
            Cmd::PlayFromQueue { part, index, id } => match self.queue.jump_to(part, index, id) {
                Some(id) => {
                    self.on_queue_changed().await;
                    self.load_current(id, 0.0);
                }
                None => tracing::debug!("queue changed since it was shown: track {} ignored", id.0),
            },
            Cmd::Next => {
                self.skip_next().await;
            }
            Cmd::SkipTrack { id, skipped } => {
                let _ = skipped.send(self.skip_track(id).await);
            }
            Cmd::Previous => self.previous().await,
            Cmd::TogglePause => self.toggle_pause().await,
            Cmd::SetPaused(paused) => self.set_paused(paused).await,
            Cmd::ResumeOnLaunch => self.resume_on_launch(),
            Cmd::AttachObservers(observers) => {
                observers.notify(&blind::public_state(&self.state, self.masks_track()));
                self.observers = *observers;
            }
            Cmd::Relabel => {
                let state = blind::public_state(&self.state, self.masks_track());
                self.observers.notify(&state);
            }
            Cmd::Seek(secs) => self.seek(secs).await,
            Cmd::SetShuffle(on) => {
                let queue = match &mut self.blind {
                    Some(b) => &mut b.saved,
                    None => &mut self.queue,
                };
                queue.set_shuffle(on, &mut self.rng);
                self.on_queue_changed().await;
            }
            Cmd::SetSuggestions(on) => self.set_suggestions(on).await,
            Cmd::SetRepeat(repeat) => {
                self.main_queue_mut().set_repeat(repeat);
                self.apply_loop_file().await;
                self.on_queue_changed().await;
            }
            Cmd::SetVolume(level) => {
                self.state.volume.set_level(level);
                self.on_volume_changed().await;
            }
            #[cfg(desktop)]
            Cmd::StepVolume(delta) => {
                self.state.volume.step(delta);
                self.on_volume_changed().await;
            }
            Cmd::SetMuted(muted) => {
                self.state.volume.set_muted(muted);
                self.on_volume_changed().await;
            }
            Cmd::SetPlaybackSettings(settings) => {
                // Applied at the next resolution: the current track is not reloaded, but
                // switching to "Ask" already offers its hi-res edition.
                if settings.hires_upgrade != self.hires_upgrade {
                    self.hires_upgrade = settings.hires_upgrade;
                    self.maybe_offer_hires();
                }
                // The preloaded next track may be in the old quality: it is requested
                // again.
                let quality = QualityPolicy::new(&settings);
                if quality != self.quality {
                    self.quality = quality;
                    self.invalidate_next().await;
                }
                self.radio.enabled = settings.auto_radio;
                self.suggestions.every = settings.suggestion_interval;
                self.pause_on_unplug = settings.pause_on_unplug;
                self.apply_cache_size(settings.cache_size).await;
                // Per-device profiles (gitea#416): normalization and exclusive mode are noted
                // for the current output before a change of output applies the next
                // one's profile.
                self.set_device_profiles(settings.device_profiles);
                self.set_sound(
                    settings.normalization,
                    settings.equalizer,
                    settings.exclusive,
                )
                .await;
                self.set_audio_device(settings.audio_device).await;
            }
            Cmd::PreviewEqGains { profile, gains } => self.preview_eq_gains(profile, &gains).await,
            Cmd::EndEqPreview => self.end_eq_preview().await,
            Cmd::AnswerHiresOffer(accept) => self.answer_hires_offer(accept).await,
            Cmd::SetSleepTimer(request) => self.set_sleep_timer(request).await,
            Cmd::HiresOffer { request, offer } => {
                if request == self.offer_req {
                    self.state.hires_offer = Some(offer);
                }
            }
            Cmd::GetState(reply) => {
                let state = blind::public_state(&self.state, self.masks_track());
                let _ = reply.send(state.into_owned());
            }
            Cmd::Flush(reply) => self.flush(move || {
                let _ = reply.send(());
            }),
            Cmd::GetQueue(reply) => {
                let _ = reply.send(self.queue_view());
            }
            Cmd::TakeHandoff(reply) => {
                let handoff = self.take_handoff().await;
                let _ = reply.send(handoff);
            }
            Cmd::ApplyHandoff(handoff, reply) => {
                let applied = self.apply_handoff(*handoff).await;
                let _ = reply.send(applied);
            }
            Cmd::GetPlayOrder(limit, reply) => {
                let _ = reply.send(self.main_queue().play_order(limit));
            }
            Cmd::BlindTest(cmd) => self.blind_cmd(cmd).await,
            Cmd::GetAudioDevices(reply) => {
                let _ = reply.send(self.output.devices());
            }
            Cmd::Resolved {
                request,
                slot,
                result,
            } => self.on_resolved(request, slot, result).await,
            Cmd::RetryConnection(request) => self.on_retry_connection(request),
            Cmd::RadioResolved {
                request,
                seed,
                result,
            } => self.on_radio_resolved(request, seed, result).await,
            Cmd::SuggestionsResolved {
                request,
                seed,
                result,
            } => self.on_suggestions_resolved(request, seed, result),
            Cmd::PlaybackTaken(taken) => self.on_playback_taken(taken).await,
        }
    }

    /// Position of the loaded track, from the engine. Unavailable while it closes a file, which
    /// mpv can say before the `eof` (#435): the last value holds, or the end of the track would
    /// look like a cut at 0 s.
    async fn on_position(&mut self, position: Option<f64>) {
        let Some(next) = position else {
            return;
        };
        let prev = self.state.time_pos;
        self.state.time_pos = next;
        // Repeat One (`loop-file=inf`) jumps back to 0 without changing track or queue:
        // wake remote clients immediately instead of waiting for the periodic resync (#189).
        if next + 1.0 < prev {
            self.state_changed = true;
            // A loop is not the lost connection's place anymore (#269).
            if self.queue.repeat() == Repeat::One {
                self.network.forget_episode();
            }
        }
        self.persist_position = true;
        self.note_listen();
        self.log_position();
        self.maybe_preload();
        self.blind_on_position().await;
    }

    pub(super) async fn handle_event(&mut self, ev: Event) {
        let opening = self.is_opening();
        let current = self.loaded && !opening;
        let s = &mut self.state;
        match ev {
            // Position and duration only hold for a loaded track: before that, they would
            // overwrite the restored position or that of the track being resolved. Right after
            // `Op::Play`, those still in the channel are the replaced file's (#269). While a seek
            // waits for the file to open, playback is not there yet.
            Event::Position(t) if current && self.pending_start.is_none() => {
                self.on_position(t).await
            }
            Event::Progress { position, cached } if current => {
                s.set_cached(cached);
                self.on_position(position).await;
            }
            // Unavailable while a file closes or between two files: ignored below, the last value
            // holds. The play log takes the end of the track from it.
            Event::Duration(Some(d)) if current => {
                s.duration = d;
                self.network.set_engine_duration(d);
            }
            // After a gapless transition, the engine sends the new track's value: a drop is
            // always applied (`set_cached`).
            Event::Cached(t) if current => s.set_cached(t),
            Event::Position(_) | Event::Progress { .. } | Event::Duration(_) | Event::Cached(_) => {
            }
            // While opening a new file, it may be the replaced one's (#269): the last one tells
            // the state once the file is open. With no track loaded, it says nothing.
            Event::Paused(p) if current => self.note_paused(p),
            Event::Paused(p) if opening => self.opening_pause = Some(p),
            Event::Paused(_) => {}
            // Before the file is open, it may be the replaced one's (#534): only noted, for
            // `on_opened`.
            Event::Buffering(b) => {
                self.engine_buffering = b;
                if current {
                    self.note_buffering(b);
                }
            }
            Event::Format(a) => s.set_output(a),
            Event::DeviceFormat(a) => s.set_device_format(a),
            Event::Driver(ao) => s.output_driver = ao,
            Event::Idle(i) => s.set_idle(i),
            Event::Advanced => self.on_advanced().await,
            Event::Devices(list) => self.on_device_list(list).await,
            Event::DefaultDevice => self.on_default_device().await,
            Event::UsbBitPerfect {
                active,
                device,
                format,
            } => self.on_usb_bit_perfect(active, device, format).await,
            Event::Started(got) => {
                if let Opening::Waiting(expected) = self.opening
                    && (expected.is_none() || got == expected)
                {
                    self.on_opened();
                } else if self.next.on_started() {
                    // The track just removed from the window starts (#289).
                    self.on_advanced().await;
                }
            }
            Event::Loaded => {
                match self.opening {
                    // Stale `file-loaded` from the replaced file while waiting for a specific id.
                    Opening::Waiting(Some(_)) => return,
                    // Engine without play/entry id (mpv 0.37): `Loaded` lifts the barrier.
                    Opening::Waiting(None) => self.on_opened(),
                    Opening::Idle => {}
                }
                if self.loaded {
                    self.failures = 0;
                    self.file_open = true;
                    self.blind_on_loaded();
                    if let Some(secs) = self.pending_start.take() {
                        self.seek_engine(secs).await;
                    }
                }
            }
            Event::Ended(end) => self.on_end_file(end).await,
            // Said of the output just opened: not while a file opens, nor once back in shared mode.
            Event::ExclusiveRefused if current && s.exclusive => self.on_exclusive_failed().await,
            Event::ExclusiveRefused => {}
            Event::Stopped => self.on_engine_stopped().await,
        }
    }

    /// The engine reported the file it was asked to play. A pause asked while it opened holds:
    /// a handoff right after a skip, for example (#289).
    fn on_opened(&mut self) {
        self.opening = Opening::Idle;
        if let Some(paused) = self.opening_pause.take() {
            self.note_paused(paused);
        }
        self.note_buffering(self.engine_buffering);
    }

    /// `false` too when the track is left or stopped: the engine's word on it does not count then.
    pub(super) fn note_buffering(&mut self, buffering: bool) {
        self.state.buffering = buffering;
        self.network.note_buffering(buffering);
    }

    fn note_paused(&mut self, paused: bool) {
        self.state.paused = paused;
        self.persist_position = true;
        self.log_paused(paused);
    }

    /// Adds to the manual queue, saying so if it was too full to take everything (#350).
    async fn enqueue(&mut self, ids: &[TrackId], next: bool) {
        let added = self.main_queue_mut().enqueue(ids, next);
        if added > 0 {
            self.on_queue_changed().await;
        }
        let refused = ids.len().saturating_sub(added);
        if refused > 0 {
            let plural = if refused > 1 { "s" } else { "" };
            self.toast(
                "error",
                trf!(
                    "File d'attente pleine : {MANUAL_MAX} titres au plus, {refused} non ajouté{plural}",
                    "Queue full: {MANUAL_MAX} tracks at most, {refused} not added"
                ),
            );
        }
    }

    /// Puts back the queue kept before a clear or a removal (gitea#349), if the current track is
    /// still the same. Any other change to the queue has already dropped it.
    pub(super) async fn restore_queue(&mut self) -> bool {
        match self.undo_queue.take() {
            Some(before) if before.current() == self.main_queue().current() => {
                *self.main_queue_mut() = before;
                self.on_queue_changed().await;
                true
            }
            _ => false,
        }
    }
}
