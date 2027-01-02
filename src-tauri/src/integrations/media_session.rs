//! Android media session (gitea#24): notification, lock screen and headphone buttons.
//!
//! The Kotlin service (`PlaybackService.kt`) publishes the session; its buttons come back here as
//! `Cmd`s, like the SMTC media keys on the desktop. The actor sends it the current track, only when
//! it changes, and the shuffle and repeat state for the notification's buttons (gitea#163). The
//! translation of the actions is tested on the desktop.

use serde::Deserialize;

use super::MediaInfo;
use crate::i18n::{Lang, tr};
use crate::player::{Cmd, Repeat};

/// Session action, sent by `Playback.command`.
#[derive(Deserialize)]
struct Raw {
    command: String,
    /// Seconds, for `seek`.
    position: Option<f64>,
    /// Shared text, for `openLink` (gitea#203).
    text: Option<String>,
    /// Pin key, for `openPin` (gitea#335).
    pin: Option<String>,
    /// State requested by a controller, for `setRepeat` and `setShuffle` (gitea#254).
    repeat: Option<Repeat>,
    shuffle: Option<bool>,
    /// Hardware volume key step in percentage points, for `remoteVolumeStep` (#192).
    delta: Option<i8>,
    /// Linked computer host and code, for `linkComputer` (#202).
    host: Option<String>,
    code: Option<String>,
    /// Android Auto (#204, #549): request number and parent node for `browse`, media id for
    /// `carPlay`, query for `carSearch` / `carPlaySearch`.
    request: Option<String>,
    parent: Option<String>,
    id: Option<String>,
    query: Option<String>,
}

/// Recognized action. Not a `Cmd` directly: dropping one in a test would pull in the notification
/// area code, and the Windows test binary no longer starts (comctl32 v6).
#[derive(Debug, PartialEq)]
enum Action {
    Play,
    Pause,
    Next,
    Previous,
    Seek(f64),
    /// Notification buttons (gitea#163): the next state is decided here, from the last state sent to the
    /// session.
    ToggleShuffle,
    CycleRepeat,
    /// Standard commands of a controller (car radio, watch…): the requested state (gitea#254).
    SetShuffle(bool),
    SetRepeat(Repeat),
    /// Tap on the notification: the app opens on "Now playing" (gitea#163).
    OpenNowPlaying,
    /// `seaglass://drive` link or app shortcut: driving mode (gitea#193).
    OpenDrive,
    /// Text received through Android's "Share" menu (gitea#203).
    OpenLink(String),
    /// Shortcut of a pin or `seaglass://pin/<key>` link (gitea#335).
    OpenPin(String),
    /// Hardware volume step forwarded to the linked PC (#192).
    RemoteVolumeStep(i8),
    /// `seaglass://link?host=…&code=…` from the PC's web remote (#202).
    LinkComputer {
        host: String,
        code: String,
    },
    /// Android Auto lists a node of the library (#204): answered through `browseResult`.
    Browse {
        request: String,
        parent: String,
    },
    /// Android Auto plays an entry of the library (#204): answered through `carPlayResult`.
    CarPlay {
        request: String,
        id: String,
    },
    /// Android Auto searches TIDAL (#549): answered through `carSearchResult`.
    CarSearch {
        request: String,
        query: String,
    },
    /// Android Auto voice search playback (#549): answered through `carPlayResult`.
    CarPlaySearch {
        request: String,
        query: String,
    },
}

impl Action {
    fn parse(json: &str) -> Option<Self> {
        let raw: Raw = serde_json::from_str(json)
            .inspect_err(|e| tracing::warn!("unreadable session action: {e}"))
            .ok()?;
        Some(match raw.command.as_str() {
            "play" => Self::Play,
            "pause" => Self::Pause,
            "next" => Self::Next,
            "previous" => Self::Previous,
            "seek" => Self::Seek(raw.position?.max(0.0)),
            "shuffle" => Self::ToggleShuffle,
            "repeat" => Self::CycleRepeat,
            "setShuffle" => Self::SetShuffle(raw.shuffle?),
            "setRepeat" => Self::SetRepeat(raw.repeat?),
            "openNowPlaying" => Self::OpenNowPlaying,
            "openDrive" => Self::OpenDrive,
            "openLink" => Self::OpenLink(raw.text?),
            "openPin" => Self::OpenPin(raw.pin?),
            "remoteVolumeStep" => {
                let delta = raw.delta?.clamp(-100, 100);
                if delta == 0 {
                    return None;
                }
                Self::RemoteVolumeStep(delta)
            }
            "linkComputer" => Self::LinkComputer {
                host: raw.host?,
                code: raw.code?,
            },
            "browse" => Self::Browse {
                request: raw.request?,
                parent: raw.parent?,
            },
            "carPlay" => Self::CarPlay {
                request: raw.request?,
                id: raw.id?,
            },
            "carSearch" => Self::CarSearch {
                request: raw.request?,
                query: raw.query?,
            },
            "carPlaySearch" => Self::CarPlaySearch {
                request: raw.request?,
                query: raw.query?,
            },
            other => {
                tracing::warn!("unknown session action: {other}");
                return None;
            }
        })
    }

    /// `None`: the action does not concern the player (`OpenNowPlaying`, `OpenDrive`…).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn into_cmd(self, modes: Modes) -> Option<Cmd> {
        Some(match self {
            Self::Play => Cmd::SetPaused(false),
            Self::Pause => Cmd::SetPaused(true),
            Self::Next => Cmd::Next,
            Self::Previous => Cmd::Previous,
            Self::Seek(secs) => Cmd::Seek(secs),
            Self::ToggleShuffle => Cmd::SetShuffle(!modes.shuffle),
            Self::CycleRepeat => Cmd::SetRepeat(next_repeat(modes.repeat)),
            Self::SetShuffle(on) => Cmd::SetShuffle(on),
            Self::SetRepeat(repeat) => Cmd::SetRepeat(repeat),
            Self::OpenNowPlaying
            | Self::OpenDrive
            | Self::OpenLink(_)
            | Self::OpenPin(_)
            | Self::RemoteVolumeStep(_)
            | Self::LinkComputer { .. }
            | Self::Browse { .. }
            | Self::CarPlay { .. }
            | Self::CarSearch { .. }
            | Self::CarPlaySearch { .. } => {
                return None;
            }
        })
    }
}

/// Shuffle and repeat as the notification shows them, with the language of their labels: sent back
/// to the session only if one of the three changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct Modes {
    shuffle: bool,
    repeat: Repeat,
    lang: Lang,
}

/// Same cycle as the playback bar's button: Off → All → One → Off.
fn next_repeat(repeat: Repeat) -> Repeat {
    match repeat {
        Repeat::Off => Repeat::All,
        Repeat::All => Repeat::One,
        Repeat::One => Repeat::Off,
    }
}

/// Arguments of the Kotlin `sessionModes` command: the state of both buttons and their labels (read
/// by TalkBack and shown by some screens).
fn modes_args(modes: Modes) -> serde_json::Value {
    let repeat_label = match modes.repeat {
        Repeat::Off => tr("Répétition désactivée", "Repeat off"),
        Repeat::All => tr("Répéter la file", "Repeat all"),
        Repeat::One => tr("Répéter le titre", "Repeat one"),
    };
    let shuffle_label = if modes.shuffle {
        tr("Lecture aléatoire activée", "Shuffle on")
    } else {
        tr("Lecture aléatoire désactivée", "Shuffle off")
    };
    serde_json::json!({
        "shuffle": modes.shuffle,
        "repeat": modes.repeat,
        "shuffleLabel": shuffle_label,
        "repeatLabel": repeat_label,
    })
}

/// Arguments of the Kotlin `nowPlaying` command (nothing = empty notification), and `media` of the
/// `preload` operation.
pub fn now_playing_args(media: Option<&MediaInfo>) -> serde_json::Value {
    match media {
        Some(m) => serde_json::json!({
            "title": m.title,
            "artist": m.artist,
            "album": m.album,
            "artworkUrl": m.cover_url,
        }),
        None => serde_json::json!({}),
    }
}

#[cfg(target_os = "android")]
pub use android::{MediaSessionHandle, start};

#[cfg(target_os = "android")]
mod android {
    use std::sync::{Arc, Mutex};

    use serde::Serialize;
    use tauri::ipc::{Channel, InvokeResponseBody};
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::mpsc;

    use super::super::{MediaInfo, NowPlaying};
    use super::{Action, Modes};
    use crate::player::Cmd;

    pub struct MediaSessionHandle {
        /// Last track sent: `NowPlaying` changes with every position.
        last: Mutex<Option<Option<MediaInfo>>>,
        /// Last button states sent, shared with the session's actions: a tap on "shuffle" flips the
        /// state shown.
        modes: Arc<Mutex<Option<Modes>>>,
        /// Sequential JNI sender so track/mode updates never overtake each other.
        tx: mpsc::UnboundedSender<(&'static str, serde_json::Value)>,
        _actions: Channel,
    }

    #[derive(Serialize)]
    struct ChannelArgs<'a> {
        channel: &'a Channel,
    }

    /// Attaches the session's actions to `player`. The Kotlin command runs as a task: the attaching
    /// happens during `setup`.
    pub fn start(app: &AppHandle, player: mpsc::Sender<Cmd>) -> MediaSessionHandle {
        let modes: Arc<Mutex<Option<Modes>>> = Arc::default();
        let shared = modes.clone();
        let ui = app.clone();
        let channel = Channel::new(move |body| {
            let InvokeResponseBody::Json(json) = body else {
                return Ok(());
            };
            let Some(action) = Action::parse(&json) else {
                return Ok(());
            };
            if let Action::OpenLink(text) = action {
                crate::commands::link::share(&ui, text);
                return Ok(());
            }
            if let Action::OpenPin(key) = action {
                crate::commands::shortcuts::request(&ui, key);
                return Ok(());
            }
            if action == Action::OpenNowPlaying {
                super::super::request_now_playing();
                if let Err(e) = ui.emit("open-now-playing", ()) {
                    tracing::warn!("\"Now playing\" not requested from the UI: {e}");
                }
                return Ok(());
            }
            if action == Action::OpenDrive {
                super::super::request_drive();
                if let Err(e) = ui.emit("open-drive", ()) {
                    tracing::warn!("driving mode not requested from the UI: {e}");
                }
                return Ok(());
            }
            if let Action::RemoteVolumeStep(delta) = action {
                ui.state::<crate::handoff::remote::RemoteControlState>()
                    .step_volume(&ui, delta);
                return Ok(());
            }
            if let Action::LinkComputer { host, code } = action {
                crate::commands::handoff::link::request_link_prefill(&ui, host, code);
                return Ok(());
            }
            if let Action::Browse { request, parent } = action {
                super::super::car::browse(&ui, request, parent);
                return Ok(());
            }
            if let Action::CarPlay { request, id } = action {
                super::super::car::play(&ui, request, id);
                return Ok(());
            }
            if let Action::CarSearch { request, query } = action {
                super::super::car::search(&ui, request, query);
                return Ok(());
            }
            if let Action::CarPlaySearch { request, query } = action {
                super::super::car::play_search(&ui, request, query);
                return Ok(());
            }
            let current = shared.lock().ok().and_then(|m| *m).unwrap_or_default();
            if let Some(cmd) = action.into_cmd(current)
                && player.try_send(cmd).is_err()
            {
                tracing::warn!("session action lost: player busy");
            }
            Ok(())
        });
        let handle = app.clone();
        let args = channel.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = tauri_plugin_seaglass_mobile::native(&handle)
                .call("sessionStart", ChannelArgs { channel: &args })
                .await
            {
                tracing::warn!("media session unavailable: {e}");
            }
        });
        let (tx, mut rx) = mpsc::unbounded_channel::<(&'static str, serde_json::Value)>();
        tauri::async_runtime::spawn(async move {
            while let Some((command, args)) = rx.recv().await {
                if let Err(e) = tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>(
                    command, args,
                )
                .await
                {
                    tracing::warn!("media session not updated ({command}): {e}");
                }
            }
        });
        MediaSessionHandle {
            last: Mutex::new(None),
            modes,
            tx,
            _actions: channel,
        }
    }

    impl MediaSessionHandle {
        pub fn update(&self, state: NowPlaying) {
            let modes = Modes {
                shuffle: state.shuffle,
                repeat: state.repeat,
                lang: crate::i18n::current(),
            };
            if let Ok(mut last) = self.modes.lock()
                && *last != Some(modes)
            {
                *last = Some(modes);
                let _ = self.tx.send(("sessionModes", super::modes_args(modes)));
            }
            let Ok(mut last) = self.last.lock() else {
                return;
            };
            if last.as_ref() == Some(&state.media) {
                return;
            }
            let args = super::now_playing_args(state.media.as_ref());
            *last = Some(state.media);
            let _ = self.tx.send(("nowPlaying", args));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_actions_are_recognized() {
        assert_eq!(Action::parse(r#"{"command":"play"}"#), Some(Action::Play));
        assert_eq!(Action::parse(r#"{"command":"pause"}"#), Some(Action::Pause));
        assert_eq!(Action::parse(r#"{"command":"next"}"#), Some(Action::Next));
        assert_eq!(
            Action::parse(r#"{"command":"previous"}"#),
            Some(Action::Previous)
        );
        assert_eq!(
            Action::parse(r#"{"command":"seek","position":61.5}"#),
            Some(Action::Seek(61.5))
        );
        assert_eq!(
            Action::parse(r#"{"command":"seek","position":-2}"#),
            Some(Action::Seek(0.0))
        );
        assert_eq!(
            Action::parse(r#"{"command":"shuffle"}"#),
            Some(Action::ToggleShuffle)
        );
        assert_eq!(
            Action::parse(r#"{"command":"repeat"}"#),
            Some(Action::CycleRepeat)
        );
        assert_eq!(
            Action::parse(r#"{"command":"setShuffle","shuffle":true}"#),
            Some(Action::SetShuffle(true))
        );
        assert_eq!(
            Action::parse(r#"{"command":"setRepeat","repeat":"all"}"#),
            Some(Action::SetRepeat(Repeat::All))
        );
        assert_eq!(Action::parse(r#"{"command":"setShuffle"}"#), None);
        assert_eq!(
            Action::parse(r#"{"command":"setRepeat","repeat":"twice"}"#),
            None
        );
        assert_eq!(
            Action::parse(r#"{"command":"openNowPlaying"}"#),
            Some(Action::OpenNowPlaying)
        );
        assert_eq!(
            Action::parse(r#"{"command":"openPin","pin":"later"}"#),
            Some(Action::OpenPin("later".into()))
        );
        assert_eq!(Action::parse(r#"{"command":"openPin"}"#), None);
        assert_eq!(
            Action::parse(r#"{"command":"remoteVolumeStep","delta":5}"#),
            Some(Action::RemoteVolumeStep(5))
        );
        assert_eq!(
            Action::parse(r#"{"command":"remoteVolumeStep","delta":-127}"#),
            Some(Action::RemoteVolumeStep(-100))
        );
        assert_eq!(
            Action::parse(r#"{"command":"remoteVolumeStep","delta":0}"#),
            None
        );
        assert_eq!(Action::parse(r#"{"command":"remoteVolumeStep"}"#), None);
        assert_eq!(
            Action::parse(r#"{"command":"openDrive"}"#),
            Some(Action::OpenDrive)
        );
        assert_eq!(
            Action::parse(r#"{"command":"openLink","text":"https://tidal.com/album/1"}"#),
            Some(Action::OpenLink("https://tidal.com/album/1".into()))
        );
        assert_eq!(
            Action::parse(
                r#"{"command":"linkComputer","host":"192.168.1.20:47801","code":"H4KX9QMT2WZP"}"#
            ),
            Some(Action::LinkComputer {
                host: "192.168.1.20:47801".into(),
                code: "H4KX9QMT2WZP".into(),
            })
        );
        assert_eq!(
            Action::parse(r#"{"command":"linkComputer","host":"192.168.1.20:47801"}"#),
            None
        );
        assert_eq!(
            Action::parse(r#"{"command":"linkComputer","code":"H4KX9QMT2WZP"}"#),
            None
        );
        assert_eq!(
            Action::parse(r#"{"command":"browse","request":"7","parent":"pins"}"#),
            Some(Action::Browse {
                request: "7".into(),
                parent: "pins".into(),
            })
        );
        assert_eq!(Action::parse(r#"{"command":"browse","request":"7"}"#), None);
        assert_eq!(
            Action::parse(r#"{"command":"carPlay","request":"9","id":"shuffle/later"}"#),
            Some(Action::CarPlay {
                request: "9".into(),
                id: "shuffle/later".into(),
            })
        );
        assert_eq!(
            Action::parse(r#"{"command":"carPlay","id":"shuffle/later"}"#),
            None
        );
        assert_eq!(
            Action::parse(r#"{"command":"carPlay","request":"9"}"#),
            None
        );
        assert_eq!(
            Action::parse(r#"{"command":"carSearch","request":"10","query":"daft punk"}"#),
            Some(Action::CarSearch {
                request: "10".into(),
                query: "daft punk".into(),
            })
        );
        assert_eq!(
            Action::parse(r#"{"command":"carSearch","request":"10"}"#),
            None
        );
        assert_eq!(
            Action::parse(r#"{"command":"carPlaySearch","request":"11","query":"discovery"}"#),
            Some(Action::CarPlaySearch {
                request: "11".into(),
                query: "discovery".into(),
            })
        );
        assert_eq!(
            Action::parse(r#"{"command":"carPlaySearch","query":"discovery"}"#),
            None
        );
        assert_eq!(Action::parse(r#"{"command":"openLink"}"#), None);
        assert_eq!(Action::parse(r#"{"command":"seek"}"#), None);
        assert_eq!(Action::parse(r#"{"command":"rewind"}"#), None);
        assert_eq!(Action::parse("not json"), None);
    }

    #[test]
    fn repeat_cycles_like_the_player_bar() {
        assert_eq!(next_repeat(Repeat::Off), Repeat::All);
        assert_eq!(next_repeat(Repeat::All), Repeat::One);
        assert_eq!(next_repeat(Repeat::One), Repeat::Off);
    }

    #[test]
    fn modes_carry_state_and_labels() {
        let modes = Modes {
            shuffle: true,
            repeat: Repeat::One,
            lang: Lang::Fr,
        };
        assert_eq!(
            modes_args(modes),
            serde_json::json!({
                "shuffle": true,
                "repeat": "one",
                "shuffleLabel": "Lecture aléatoire activée",
                "repeatLabel": "Répéter le titre",
            })
        );
    }

    #[test]
    fn now_playing_carries_the_cover() {
        let media = MediaInfo {
            track_id: 1,
            title: "Time".into(),
            artist: "Pink Floyd".into(),
            album: "The Dark Side of the Moon".into(),
            cover_url: Some("https://resources.tidal.com/images/a/b/640x640.jpg".into()),
            duration: 413.0,
        };
        assert_eq!(
            now_playing_args(Some(&media)),
            serde_json::json!({
                "title": "Time",
                "artist": "Pink Floyd",
                "album": "The Dark Side of the Moon",
                "artworkUrl": "https://resources.tidal.com/images/a/b/640x640.jpg",
            })
        );
        assert_eq!(now_playing_args(None), serde_json::json!({}));
    }
}
