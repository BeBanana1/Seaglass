//! Media3 engine (Android, gitea#24): translates `engine::Op` into commands of the Kotlin plugin
//! (`Playback.kt`) and its JSON events into `engine::Event`. Pure logic tested (also
//! on the desktop); only `Media3Engine` exists on Android alone.
//!
//! On Android, the MPD is passed to Media3 as a `data:` URL: no local server, so nothing
//! reachable by the phone's other apps.

// Outside Android, only the tests use this module.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::engine::{AudioParams, End, Event, Filters, Op};
use crate::integrations::media_session::now_playing_args;

/// MPD as a `data:` URL for Media3.
pub fn data_url(mpd: &str) -> String {
    format!(
        "data:application/dash+xml;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(mpd)
    )
}

/// Arguments of the Kotlin `engine` command; `None` for an operation with no meaning on
/// Android (mpv's cache, output device).
pub fn op_args(op: &Op) -> Option<Value> {
    Some(match op {
        // The equalizer (gitea#467) applies to the whole playback: it goes out with `play` and
        // `currentGain`, the preloaded one does not carry it.
        Op::Play {
            url,
            start,
            filters,
        } => {
            json!({"op": "play", "url": url, "start": start, "gain": filters.gain, "eq": eq_args(filters)})
        }
        Op::Preload {
            url,
            filters,
            media,
        } => {
            let media = now_playing_args(media.as_ref());
            json!({"op": "preload", "url": url, "gain": filters.gain, "media": media})
        }
        Op::RemoveNext => json!({"op": "removeNext"}),
        Op::DropPrevious => json!({"op": "dropPrevious"}),
        Op::Stop => json!({"op": "stop"}),
        Op::Interrupt { paused, position } => {
            json!({"op": "interrupt", "paused": paused, "position": position})
        }
        Op::TogglePause => json!({"op": "togglePause"}),
        Op::SetPaused(paused) => json!({"op": "setPaused", "paused": paused}),
        Op::Seek(secs) => json!({"op": "seek", "position": secs}),
        Op::LoopCurrent(on) => json!({"op": "loop", "on": on}),
        Op::Volume { level, muted } => json!({"op": "volume", "level": level, "muted": muted}),
        Op::CurrentFilters(filters) => {
            json!({"op": "currentGain", "gain": filters.gain, "eq": eq_args(filters)})
        }
        Op::PreviewFilters(filters) => {
            json!({"op": "previewGain", "gain": filters.gain, "eq": eq_args(filters)})
        }
        Op::Exclusive(on) => json!({"op": "exclusive", "on": on}),
        Op::CacheSize(_) | Op::OutputDevice(_) => return None,
    })
}

/// Equalizer profile for `Equalizer.kt`: effective preamp and filters, or `null`.
fn eq_args(filters: &Filters) -> Value {
    filters.eq.as_deref().map_or(
        Value::Null,
        |p| json!({"preamp": p.effective_preamp(), "filters": p.filters}),
    )
}

/// Event sent by `Playback.kt` (`type` field).
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Native {
    /// `cached`: Media3's `bufferedPosition` (gitea#453).
    Position {
        value: Option<f64>,
        cached: Option<f64>,
    },
    Duration {
        value: Option<f64>,
    },
    Paused {
        value: bool,
    },
    Buffering {
        value: bool,
    },
    Idle {
        value: bool,
    },
    Driver {
        value: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Format {
        format: String,
        samplerate: u32,
        channel_count: u32,
    },
    #[serde(rename_all = "camelCase")]
    UsbBitPerfect {
        active: bool,
        device: Option<String>,
        format: Option<String>,
        samplerate: Option<u32>,
        channel_count: Option<u32>,
    },
    Started {
        id: Option<i64>,
    },
    Loaded,
    Advanced,
    Ended {
        reason: String,
        error: Option<String>,
    },
}

/// Media3 gave up on the stream's connection (`PlaybackException` code name first in the
/// detail, `Playback.onPlayerError`), after its own retries (#238). A refused URL
/// (`ERROR_CODE_IO_BAD_HTTP_STATUS`) is not one: it gets a new URL.
fn is_network_error(detail: &str) -> bool {
    detail.starts_with("ERROR_CODE_IO_NETWORK_CONNECTION_")
}

/// Engine event; `None` if it is unreadable (logged) or of no interest.
pub fn translate(json: &str) -> Option<Event> {
    let native = match serde_json::from_str::<Native>(json) {
        Ok(native) => native,
        Err(e) => {
            tracing::warn!("unreadable Media3 event: {e}");
            return None;
        }
    };
    Some(match native {
        Native::Position { value, cached } => Event::Progress {
            position: value,
            cached,
        },
        Native::Duration { value } => Event::Duration(value),
        Native::Paused { value } => Event::Paused(value),
        Native::Buffering { value } => Event::Buffering(value),
        Native::Idle { value } => Event::Idle(value),
        Native::Driver { value } => Event::Driver(value),
        Native::Format {
            format,
            samplerate,
            channel_count,
        } => Event::Format(Some(AudioParams {
            format,
            samplerate,
            channel_count,
        })),
        Native::UsbBitPerfect {
            active,
            device,
            format,
            samplerate,
            channel_count,
        } => {
            let format = match (active, format, samplerate, channel_count) {
                (true, Some(format), Some(samplerate), Some(channel_count)) => Some(AudioParams {
                    format,
                    samplerate,
                    channel_count,
                }),
                _ => None,
            };
            Event::UsbBitPerfect {
                active,
                device,
                format,
            }
        }
        Native::Started { id } => Event::Started(id),
        Native::Loaded => Event::Loaded,
        Native::Advanced => Event::Advanced,
        Native::Ended { reason, error } => Event::Ended(match reason.as_str() {
            "eof" => End::Eof,
            _ if error.as_deref().is_some_and(is_network_error) => End::Network(error),
            _ => End::Error(error),
        }),
    })
}

#[cfg(target_os = "android")]
pub use android::{Launch, Media3Engine};

#[cfg(target_os = "android")]
mod android {
    use std::sync::atomic::{AtomicI64, Ordering};

    use serde::Serialize;
    use tauri::AppHandle;
    use tauri::ipc::{Channel, InvokeResponseBody};
    use tokio::sync::mpsc;

    use crate::engine::{Engine, Event, Op};
    use crate::mpv::CacheSize;

    pub struct Media3Engine {
        /// Kept for the life of the engine: the Kotlin events arrive there.
        _events: Channel,
        next_play_id: AtomicI64,
    }

    #[derive(Serialize)]
    struct EngineStartArgs<'a> {
        channel: &'a Channel,
        exclusive: bool,
    }

    pub struct Launch {
        pub app: AppHandle,
    }

    impl Launch {
        /// Media3 does not report an engine stop: no restart to prevent.
        pub fn may_restart(&self) -> bool {
            true
        }

        /// Creates the Kotlin player and wires its events to `events`. The cache and the
        /// output device are desktop settings; `exclusive` turns on Android 14+ USB DAC
        /// bit-perfect mode (#549).
        pub async fn start(
            &self,
            _cache: CacheSize,
            _audio_device: Option<&str>,
            exclusive: bool,
            events: mpsc::Sender<Event>,
        ) -> Result<Media3Engine, String> {
            // The channel is called back on Android's main thread, which must never
            // wait for the actor (the actor may wait for that thread): unbounded queue,
            // drained by a task.
            let (raw_tx, mut raw_rx) = mpsc::unbounded_channel();
            tauri::async_runtime::spawn(async move {
                while let Some(ev) = raw_rx.recv().await {
                    if events.send(ev).await.is_err() {
                        break;
                    }
                }
            });
            let channel = Channel::new(move |body| {
                if let InvokeResponseBody::Json(json) = body
                    && let Some(ev) = super::translate(&json)
                {
                    let _ = raw_tx.send(ev);
                }
                Ok(())
            });
            tauri_plugin_seaglass_mobile::native(&self.app)
                .call(
                    "engineStart",
                    EngineStartArgs {
                        channel: &channel,
                        exclusive,
                    },
                )
                .await?;
            Ok(Media3Engine {
                _events: channel,
                next_play_id: AtomicI64::new(1),
            })
        }
    }

    impl Engine for Media3Engine {
        async fn apply(&self, op: Op) -> Result<Option<i64>, String> {
            let Some(mut args) = super::op_args(&op) else {
                return Ok(None);
            };
            let play_id = if matches!(op, Op::Play { .. }) {
                let id = self.next_play_id.fetch_add(1, Ordering::Relaxed);
                if let Some(obj) = args.as_object_mut() {
                    obj.insert("playId".into(), serde_json::Value::from(id));
                }
                Some(id)
            } else {
                None
            };
            // Through direct JNI: playback goes on when the app is swiped away from the recents,
            // with no activity for the plugin commands (gitea#169).
            tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>("engine", args)
                .await
                .map(|_| play_id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ops_follow_the_kotlin_arguments() {
        let play = Op::Play {
            url: "data:x".into(),
            start: 12.5,
            filters: crate::engine::Filters {
                gain: Some(-3.0),
                eq: None,
            },
        };
        assert_eq!(
            op_args(&play),
            Some(json!({"op": "play", "url": "data:x", "start": 12.5, "gain": -3.0, "eq": null}))
        );
        // The entry carries what the notification shows once it plays (#451).
        let track = crate::jam::testing::track(7);
        let preload = |media| Op::Preload {
            url: "u".into(),
            filters: crate::engine::Filters::default(),
            media,
        };
        assert_eq!(
            op_args(&preload(Some(crate::integrations::MediaInfo::of(&track)))),
            Some(json!({"op": "preload", "url": "u", "gain": null, "media": {
                "title": track.title,
                "artist": "A, B",
                "album": track.album.title,
                "artworkUrl": track.album.cover_url,
            }}))
        );
        assert_eq!(
            op_args(&preload(None)),
            Some(json!({"op": "preload", "url": "u", "gain": null, "media": {}}))
        );
        // Equalizer (gitea#467): effective preamp and filters, with the current track.
        let eq = crate::engine::Filters {
            gain: None,
            eq: Some(std::sync::Arc::new(crate::player::eq::EqProfile {
                id: 1,
                name: "HD 600".into(),
                preamp: None,
                filters: vec![crate::player::eq::Filter {
                    kind: crate::player::eq::FilterKind::LowShelf,
                    freq: 105.0,
                    gain: 5.5,
                    q: 0.7,
                }],
            })),
        };
        let args = |op| {
            json!({"op": op, "gain": null, "eq": {
                "preamp": -5.5,
                "filters": [{"kind": "lowShelf", "freq": 105.0, "gain": 5.5, "q": 0.7}],
            }})
        };
        assert_eq!(
            op_args(&Op::CurrentFilters(eq.clone())),
            Some(args("currentGain"))
        );
        assert_eq!(op_args(&Op::PreviewFilters(eq)), Some(args("previewGain")));
        assert_eq!(
            op_args(&Op::Seek(42.0)),
            Some(json!({"op": "seek", "position": 42.0}))
        );
        assert_eq!(
            op_args(&Op::Volume {
                level: 60,
                muted: false
            }),
            Some(json!({"op": "volume", "level": 60, "muted": false}))
        );
        assert_eq!(
            op_args(&Op::LoopCurrent(true)),
            Some(json!({"op": "loop", "on": true}))
        );
        assert_eq!(
            op_args(&Op::Interrupt {
                paused: true,
                position: 80.0
            }),
            Some(json!({"op": "interrupt", "paused": true, "position": 80.0}))
        );
        assert_eq!(
            op_args(&Op::Exclusive(true)),
            Some(json!({"op": "exclusive", "on": true}))
        );
        assert_eq!(
            op_args(&Op::Exclusive(false)),
            Some(json!({"op": "exclusive", "on": false}))
        );
        assert_eq!(op_args(&Op::OutputDevice("auto".into())), None);
    }

    #[test]
    fn native_events_are_translated() {
        assert_eq!(
            translate(r#"{"type":"position","value":1.25,"cached":80.5}"#),
            Some(Event::Progress {
                position: Some(1.25),
                cached: Some(80.5)
            })
        );
        assert_eq!(
            translate(r#"{"type":"position"}"#),
            Some(Event::Progress {
                position: None,
                cached: None
            })
        );
        assert_eq!(
            translate(r#"{"type":"paused","value":true}"#),
            Some(Event::Paused(true))
        );
        assert_eq!(
            translate(r#"{"type":"started","id":42}"#),
            Some(Event::Started(Some(42)))
        );
        assert_eq!(
            translate(r#"{"type":"started"}"#),
            Some(Event::Started(None))
        );
        assert_eq!(translate(r#"{"type":"advanced"}"#), Some(Event::Advanced));
        assert_eq!(
            translate(r#"{"type":"format","format":"s16","samplerate":44100,"channelCount":2}"#),
            Some(Event::Format(Some(AudioParams {
                format: "s16".into(),
                samplerate: 44_100,
                channel_count: 2,
            })))
        );
        assert_eq!(
            translate(r#"{"type":"ended","reason":"eof"}"#),
            Some(Event::Ended(End::Eof))
        );
        assert_eq!(
            translate(
                r#"{"type":"ended","reason":"error","error":"ERROR_CODE_IO_BAD_HTTP_STATUS"}"#
            ),
            Some(Event::Ended(End::Error(Some(
                "ERROR_CODE_IO_BAD_HTTP_STATUS".into()
            ))))
        );
        assert_eq!(
            translate(
                r#"{"type":"ended","reason":"error","error":"ERROR_CODE_IO_NETWORK_CONNECTION_FAILED : Unable to connect"}"#
            ),
            Some(Event::Ended(End::Network(Some(
                "ERROR_CODE_IO_NETWORK_CONNECTION_FAILED : Unable to connect".into()
            ))))
        );
        assert_eq!(
            translate(
                r#"{"type":"usbBitPerfect","active":true,"device":"FiiO KA13","format":"s24","samplerate":96000,"channelCount":2}"#
            ),
            Some(Event::UsbBitPerfect {
                active: true,
                device: Some("FiiO KA13".into()),
                format: Some(AudioParams {
                    format: "s24".into(),
                    samplerate: 96_000,
                    channel_count: 2,
                }),
            })
        );
        assert_eq!(
            translate(r#"{"type":"usbBitPerfect","active":false}"#),
            Some(Event::UsbBitPerfect {
                active: false,
                device: None,
                format: None,
            })
        );
        assert_eq!(translate(r#"{"type":"unknown"}"#), None);
    }

    #[test]
    fn only_connection_codes_are_network_errors() {
        assert!(is_network_error("ERROR_CODE_IO_NETWORK_CONNECTION_FAILED"));
        assert!(is_network_error(
            "ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT : timeout"
        ));
        assert!(!is_network_error("ERROR_CODE_IO_BAD_HTTP_STATUS : 403"));
        assert!(!is_network_error("ERROR_CODE_DECODING_FAILED"));
    }

    #[test]
    fn mpd_goes_in_a_data_url() {
        assert_eq!(
            data_url("<MPD/>"),
            "data:application/dash+xml;base64,PE1QRC8+"
        );
    }
}
