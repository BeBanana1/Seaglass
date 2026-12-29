//! System integrations: they receive a summary of the player's state (`NowPlaying`) and send their
//! actions (media keys…) back to the actor as `Cmd`s.

#[cfg(any(target_os = "android", test))]
pub mod car;
#[cfg(desktop)]
pub mod discord;
#[cfg(desktop)]
pub mod hotkeys;
#[cfg(any(target_os = "macos", test))]
pub mod media_center;
#[cfg(any(target_os = "android", test))]
pub mod media_session;
#[cfg(desktop)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod menu_bar;
#[cfg(any(target_os = "linux", test))]
pub mod mpris;
pub mod notify;
#[cfg(desktop)]
pub mod page_visibility;
// The player's unit tests note the scrobbles instead of sending them (`player/emit.rs`).
#[cfg_attr(test, allow(dead_code))]
pub mod scrobble;
#[cfg(windows)]
pub mod smtc;
#[cfg(windows)]
pub mod thumbbar;
#[cfg(desktop)]
pub mod tray;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::player::{PlayerState, Repeat};
use crate::tidal::models::Track;

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// For the services other than TIDAL (scrobbling) and the covers macOS shows.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn http_client() -> Result<reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .https_only(true)
                .timeout(HTTP_TIMEOUT)
                .user_agent(concat!("Seaglass/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| e.to_string())
        })
        .clone()
}

/// A tap on the Android notification asks for "Now playing" (gitea#163). Kept until the UI takes it:
/// reopened after a swipe from the recents, the WebView does not exist yet when the request
/// arrives.
static NOW_PLAYING_REQUEST: AtomicBool = AtomicBool::new(false);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn request_now_playing() {
    NOW_PLAYING_REQUEST.store(true, Ordering::Relaxed);
}

/// True only once per request.
pub fn take_now_playing_request() -> bool {
    NOW_PLAYING_REQUEST.swap(false, Ordering::Relaxed)
}

/// Driving mode requested by the `seaglass://drive` link or the app shortcut (gitea#193), kept like "Now
/// playing" until the UI takes it.
static DRIVE_REQUEST: AtomicBool = AtomicBool::new(false);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn request_drive() {
    DRIVE_REQUEST.store(true, Ordering::Relaxed);
}

/// True only once per request.
pub fn take_drive_request() -> bool {
    DRIVE_REQUEST.swap(false, Ordering::Relaxed)
}

/// Notifies Android Auto that a node of its browse tree changed (`"root"` or `"pins"`, #204).
/// No-op outside Android.
pub fn notify_car_library_changed(parent: &'static str) {
    #[cfg(target_os = "android")]
    car::notify_changed(parent);
    #[cfg(not(target_os = "android"))]
    let _ = parent;
}

/// Integrations attached to the player, notified on every state change it emits.
#[derive(Default)]
pub struct Observers {
    #[cfg(windows)]
    pub smtc: Option<smtc::SmtcHandle>,
    #[cfg(windows)]
    pub thumbbar: Option<thumbbar::ThumbBarHandle>,
    #[cfg(target_os = "linux")]
    pub mpris: Option<mpris::MprisHandle>,
    #[cfg(target_os = "macos")]
    pub media_center: Option<media_center::MediaCenterHandle>,
    #[cfg(desktop)]
    pub tray: Option<tray::TrayHandle>,
    #[cfg(desktop)]
    pub discord: Option<discord::DiscordHandle>,
    #[cfg(target_os = "android")]
    pub media_session: Option<media_session::MediaSessionHandle>,
}

impl Observers {
    pub fn notify(&self, state: &PlayerState) {
        #[cfg(windows)]
        if let Some(thumbbar) = &self.thumbbar {
            thumbbar.update(state);
        }
        #[cfg(desktop)]
        if let Some(tray) = &self.tray {
            tray.update(state);
        }
        let needs_now_playing = {
            #[cfg(windows)]
            let w = self.smtc.is_some();
            #[cfg(not(windows))]
            let w = false;
            #[cfg(target_os = "linux")]
            let l = self.mpris.is_some();
            #[cfg(not(target_os = "linux"))]
            let l = false;
            #[cfg(target_os = "macos")]
            let m = self.media_center.is_some();
            #[cfg(not(target_os = "macos"))]
            let m = false;
            #[cfg(desktop)]
            let d = self.discord.is_some();
            #[cfg(not(desktop))]
            let d = false;
            #[cfg(target_os = "android")]
            let a = self.media_session.is_some();
            #[cfg(not(target_os = "android"))]
            let a = false;
            w || l || m || d || a
        };
        if !needs_now_playing {
            return;
        }
        let now_playing = NowPlaying::from_player(state);
        #[cfg(windows)]
        if let Some(smtc) = &self.smtc {
            smtc.update(now_playing.clone());
        }
        #[cfg(target_os = "linux")]
        if let Some(mpris) = &self.mpris {
            mpris.update(now_playing.clone());
        }
        #[cfg(target_os = "macos")]
        if let Some(center) = &self.media_center {
            center.update(&now_playing);
        }
        #[cfg(desktop)]
        if let Some(discord) = &self.discord {
            discord.update(now_playing.clone());
        }
        #[cfg(target_os = "android")]
        if let Some(session) = &self.media_session {
            session.update(now_playing);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    pub track_id: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    /// Seconds.
    pub duration: f64,
}

impl MediaInfo {
    /// `track` as the system shows it, with TIDAL's duration.
    pub fn of(track: &Track) -> Self {
        Self {
            track_id: track.id.0,
            title: match &track.version {
                Some(v) => format!("{} ({v})", track.title),
                None => track.title.clone(),
            },
            artist: track
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            album: track.album.title.clone(),
            cover_url: track.album.cover_url.clone(),
            duration: f64::from(track.duration),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Stopped,
    Changing,
    Playing,
    Paused,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NowPlaying {
    pub media: Option<MediaInfo>,
    pub status: PlaybackStatus,
    pub position: f64,
    pub has_next: bool,
    pub has_previous: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// 0.0–1.0, 0 when muted (MPRIS).
    pub volume: f64,
}

impl NowPlaying {
    pub fn from_player(s: &PlayerState) -> Self {
        let media = s.track.as_ref().map(|t| {
            let mut media = MediaInfo::of(t);
            if s.duration > 0.0 {
                media.duration = s.duration;
            }
            media
        });
        // A restored track (paused, mpv idle) stays "paused": the media keys can then start
        // playback again.
        let status = if media.is_none() {
            PlaybackStatus::Stopped
        } else if s.loading || s.buffering {
            PlaybackStatus::Changing
        } else if s.paused {
            PlaybackStatus::Paused
        } else if s.idle {
            PlaybackStatus::Stopped
        } else {
            PlaybackStatus::Playing
        };
        Self {
            media,
            status,
            position: s.time_pos,
            has_next: s.has_next,
            has_previous: s.has_previous || s.track.is_some(),
            shuffle: s.shuffle,
            repeat: s.repeat,
            volume: if s.volume.muted {
                0.0
            } else {
                f64::from(s.volume.level) / 100.0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidal::models::{AlbumRef, ArtistRef, Track, TrackId};

    fn state() -> PlayerState {
        PlayerState {
            track: Some(Track {
                id: TrackId(1),
                title: "Time".into(),
                version: Some("Live".into()),
                duration: 276,
                artists: vec![
                    ArtistRef {
                        id: 1,
                        name: "A".into(),
                    },
                    ArtistRef {
                        id: 2,
                        name: "B".into(),
                    },
                ],
                album: AlbumRef {
                    id: 3,
                    title: "Inception".into(),
                    cover_url: None,
                    cover_small_url: None,
                    cover_large_url: None,
                    color: None,
                },
                explicit: false,
                ai: false,
                hires: true,
                isrc: None,
            }),
            ..PlayerState::default()
        }
    }

    #[test]
    fn metadata_and_status() {
        let mut s = state();
        let np = NowPlaying::from_player(&s);
        assert_eq!(np.status, PlaybackStatus::Playing);
        let media = np.media.unwrap();
        assert_eq!(media.title, "Time (Live)");
        assert_eq!(media.artist, "A, B");
        assert_eq!(media.duration, 276.0);

        s.paused = true;
        s.idle = true;
        assert_eq!(NowPlaying::from_player(&s).status, PlaybackStatus::Paused);
        s.loading = true;
        assert_eq!(NowPlaying::from_player(&s).status, PlaybackStatus::Changing);
        s.track = None;
        assert_eq!(NowPlaying::from_player(&s).status, PlaybackStatus::Stopped);
    }
}
