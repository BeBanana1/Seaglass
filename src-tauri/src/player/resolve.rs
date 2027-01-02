//! From a track to what the engine plays (#546): metadata and stream requested outside the actor,
//! then handed to the engine as entry 0 (current track) or 1 (preloaded one). The window itself is in
//! `playback.rs`.

use super::actor::{Cmd, Opening, Player, Slot};
use super::command::Unresolved;
use super::next_slot::NextSlot;
use super::report::now_ms;
use super::settings::HiresUpgrade;
use super::upgrade;
use crate::engine::Op;
use crate::i18n::tr;
use crate::integrations::MediaInfo;
use crate::tidal::models::{AudioQuality, Stream, StreamSource, StreamUse, Track, TrackId};

impl Player {
    /// Resolves metadata and stream outside the actor, which stays responsive meanwhile.
    /// The stream may come from another hi-res edition (`upgrade::resolve_stream`): the queue
    /// and the display keep `id`. In "Ask" mode, only for an album whose offer was accepted.
    pub(super) fn resolve(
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
