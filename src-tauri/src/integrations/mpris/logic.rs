//! Pure MPRIS logic (gitea#312): what the D-Bus server exposes and what it must signal, computed from
//! `NowPlaying`. Compiled everywhere for the tests, used on Linux.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::time::Instant;

use crate::integrations::{MediaInfo, NowPlaying, PlaybackStatus};
use crate::player::Repeat;

/// Prefix of the `mpris:trackid`s: a D-Bus path specific to the app, followed by the identifier.
const TRACK_PATH_PREFIX: &str = "/dev/seaglass/app/track/";
/// `mpris:trackid` reserved by the specification when nothing is loaded.
pub const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
/// Tolerated gap between the received position and the estimated one before signaling a jump.
const SEEK_TOLERANCE: f64 = 1.5;

pub fn track_path(id: u64) -> String {
    format!("{TRACK_PATH_PREFIX}{id}")
}

/// Microseconds, the unit of MPRIS positions.
pub fn micros(seconds: f64) -> i64 {
    (seconds.max(0.0) * 1_000_000.0).round() as i64
}

pub fn seconds(micros: i64) -> f64 {
    micros as f64 / 1_000_000.0
}

/// MPRIS `PlaybackStatus`. `Changing` (loading, buffering) does not exist on the MPRIS side:
/// `None`, the previous status is kept.
fn status_str(status: PlaybackStatus) -> Option<&'static str> {
    match status {
        PlaybackStatus::Stopped => Some("Stopped"),
        PlaybackStatus::Changing => None,
        PlaybackStatus::Playing => Some("Playing"),
        PlaybackStatus::Paused => Some("Paused"),
    }
}

pub fn loop_status(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Off => "None",
        Repeat::All => "Playlist",
        Repeat::One => "Track",
    }
}

pub fn parse_loop_status(value: &str) -> Option<Repeat> {
    match value {
        "None" => Some(Repeat::Off),
        "Playlist" => Some(Repeat::All),
        "Track" => Some(Repeat::One),
        _ => None,
    }
}

/// Player level (0–100) for an MPRIS `Volume` (0.0–1.0, anything above brought back to 1.0).
pub fn volume_level(volume: f64) -> u8 {
    if volume.is_nan() {
        return 0;
    }
    (volume.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Command from `Seek` or `SetPosition`, turned into a `Cmd` by the server. No `Cmd` here: dropping
/// one in a test pulls in the notification area code, and the Windows test binary no longer starts
/// (comctl32 v6, see `docs/android.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Jump {
    To(f64),
    Next,
}

/// A track's metadata, before its conversion to a D-Bus dictionary.
#[derive(Debug, Clone, PartialEq)]
pub struct Metadata {
    pub track_id: String,
    pub length: i64,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub art_url: Option<String>,
}

impl Metadata {
    fn from_media(m: &MediaInfo) -> Self {
        Self {
            track_id: track_path(m.track_id),
            length: micros(m.duration),
            title: m.title.clone(),
            // `NowPlaying` carries the artists already joined: a single entry is enough for
            // display, and `xesam:artist` stays a list as the specification requires.
            artists: vec![m.artist.clone()],
            album: m.album.clone(),
            art_url: m.cover_url.clone(),
        }
    }
}

/// Properties to signal through `PropertiesChanged` after an update, and a possible jump (`Seeked`
/// signal, in seconds).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Changes {
    pub metadata: bool,
    pub status: bool,
    pub loop_status: bool,
    pub shuffle: bool,
    pub volume: bool,
    /// `CanGoNext`, `CanGoPrevious`, `CanPlay`, `CanPause`, `CanSeek`.
    pub controls: bool,
    pub seeked: Option<f64>,
}

/// Last known position point, to estimate it between two updates.
#[derive(Debug, Clone, Copy)]
struct Clock {
    at: Instant,
    position: f64,
    running: bool,
}

impl Clock {
    fn position_at(&self, now: Instant) -> f64 {
        if self.running {
            self.position + now.saturating_duration_since(self.at).as_secs_f64()
        } else {
            self.position
        }
    }
}

/// State exposed on the bus, held by the `Player` interface.
#[derive(Debug, Clone)]
pub struct State {
    np: Option<NowPlaying>,
    status: &'static str,
    clock: Option<Clock>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            np: None,
            status: "Stopped",
            clock: None,
        }
    }
}

impl State {
    /// Takes a new player state and tells what changed.
    pub fn update(&mut self, np: NowPlaying, now: Instant) -> Changes {
        let status = status_str(np.status).unwrap_or(self.status);
        let last = self.np.as_ref();
        let same_track = last.and_then(|l| l.media.as_ref().map(|m| m.track_id))
            == np.media.as_ref().map(|m| m.track_id);
        let seeked = match (self.clock, same_track && np.media.is_some()) {
            (Some(clock), true)
                if (np.position - clock.position_at(now)).abs() > SEEK_TOLERANCE =>
            {
                Some(np.position)
            }
            _ => None,
        };
        let changes = Changes {
            metadata: last.map(|l| &l.media) != Some(&np.media),
            status: status != self.status,
            loop_status: last.map(|l| l.repeat) != Some(np.repeat),
            shuffle: last.map(|l| l.shuffle) != Some(np.shuffle),
            volume: last.map(|l| l.volume) != Some(np.volume),
            controls: last.map(controls) != Some(controls(&np)),
            seeked,
        };
        self.clock = Some(Clock {
            at: now,
            position: np.position,
            running: status == "Playing",
        });
        self.status = status;
        self.np = Some(np);
        changes
    }

    /// A change asked for on the bus and handed to the player, exposed without waiting for its
    /// answer (#538): `zbus` signals the property as soon as its setter returns, and would read the
    /// former value. The player's next state has the last word.
    pub fn expect(&mut self, change: impl FnOnce(&mut NowPlaying)) {
        if let Some(np) = &mut self.np {
            change(np);
        }
    }

    pub fn status(&self) -> &'static str {
        self.status
    }

    pub fn now_playing(&self) -> Option<&NowPlaying> {
        self.np.as_ref()
    }

    pub fn metadata(&self) -> Option<Metadata> {
        self.media().map(Metadata::from_media)
    }

    fn media(&self) -> Option<&MediaInfo> {
        self.np.as_ref().and_then(|np| np.media.as_ref())
    }

    fn duration(&self) -> f64 {
        self.media().map_or(0.0, |m| m.duration)
    }

    /// Estimated position, bounded by the track's duration.
    pub fn position(&self, now: Instant) -> f64 {
        let Some(clock) = self.clock.filter(|_| self.media().is_some()) else {
            return 0.0;
        };
        let position = clock.position_at(now);
        let duration = self.duration();
        if duration > 0.0 {
            position.min(duration)
        } else {
            position
        }
    }

    pub fn can_play(&self) -> bool {
        self.media().is_some()
    }

    pub fn can_seek(&self) -> bool {
        self.duration() > 0.0
    }

    pub fn can_go_next(&self) -> bool {
        self.np.as_ref().is_some_and(|np| np.has_next)
    }

    pub fn can_go_previous(&self) -> bool {
        self.np.as_ref().is_some_and(|np| np.has_previous)
    }

    /// `Seek(offset)`: relative position. Past the end, the specification asks to go to the next
    /// track; before the start, to go back to 0.
    pub fn seek(&self, offset: i64, now: Instant) -> Option<Jump> {
        if !self.can_seek() {
            return None;
        }
        let target = self.position(now) + seconds(offset);
        if target >= self.duration() {
            Some(Jump::Next)
        } else {
            Some(Jump::To(target.max(0.0)))
        }
    }

    /// `SetPosition(trackid, position)`: ignored if the track changed in the meantime or if the
    /// position falls outside the track, as the specification requires.
    pub fn set_position(&self, track_id: &str, position: i64) -> Option<Jump> {
        let media = self.media()?;
        let target = seconds(position);
        (self.can_seek()
            && track_id == track_path(media.track_id)
            && (0.0..=media.duration).contains(&target))
        .then_some(Jump::To(target))
    }
}

fn controls(np: &NowPlaying) -> (bool, bool, bool, bool) {
    let duration = np.media.as_ref().map_or(0.0, |m| m.duration);
    (
        np.has_next,
        np.has_previous,
        np.media.is_some(),
        duration > 0.0,
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn np(track_id: u64, status: PlaybackStatus, position: f64) -> NowPlaying {
        NowPlaying {
            media: Some(MediaInfo {
                track_id,
                title: "Time".into(),
                artist: "Pink Floyd".into(),
                album: "The Dark Side of the Moon".into(),
                cover_url: Some("https://resources.tidal.com/images/a/b/640x640.jpg".into()),
                duration: 413.0,
            }),
            status,
            position,
            has_next: true,
            has_previous: true,
            shuffle: false,
            repeat: Repeat::Off,
            volume: 1.0,
        }
    }

    #[test]
    fn first_update_reports_everything() {
        let mut state = State::default();
        let changes = state.update(np(1, PlaybackStatus::Playing, 0.0), Instant::now());
        assert!(changes.metadata && changes.status && changes.loop_status);
        assert!(changes.shuffle && changes.volume && changes.controls);
        assert_eq!(changes.seeked, None);
        assert_eq!(state.status(), "Playing");
        let meta = state.metadata().unwrap();
        assert_eq!(meta.track_id, "/dev/seaglass/app/track/1");
        assert_eq!(meta.length, 413_000_000);
        assert_eq!(meta.artists, vec!["Pink Floyd".to_owned()]);
    }

    #[test]
    fn position_ticks_change_nothing() {
        let t0 = Instant::now();
        let mut state = State::default();
        state.update(np(1, PlaybackStatus::Playing, 10.0), t0);
        let changes = state.update(
            np(1, PlaybackStatus::Playing, 12.0),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(changes, Changes::default());
        let estimated = state.position(t0 + Duration::from_millis(2500));
        assert!((estimated - 12.5).abs() < 1e-6);
    }

    #[test]
    fn jump_emits_seeked_but_not_on_track_change() {
        let t0 = Instant::now();
        let mut state = State::default();
        state.update(np(1, PlaybackStatus::Playing, 10.0), t0);
        let changes = state.update(np(1, PlaybackStatus::Playing, 200.0), t0);
        assert_eq!(changes.seeked, Some(200.0));
        let changes = state.update(np(2, PlaybackStatus::Playing, 0.0), t0);
        assert!(changes.metadata);
        assert_eq!(changes.seeked, None);
    }

    #[test]
    fn paused_position_does_not_advance() {
        let t0 = Instant::now();
        let mut state = State::default();
        state.update(np(1, PlaybackStatus::Paused, 30.0), t0);
        assert_eq!(state.position(t0 + Duration::from_secs(10)), 30.0);
        // Staying paused for 10 s is not a jump.
        let changes = state.update(
            np(1, PlaybackStatus::Paused, 30.0),
            t0 + Duration::from_secs(10),
        );
        assert_eq!(changes.seeked, None);
    }

    #[test]
    fn changing_keeps_previous_status() {
        let mut state = State::default();
        state.update(np(1, PlaybackStatus::Paused, 0.0), Instant::now());
        let changes = state.update(np(1, PlaybackStatus::Changing, 0.0), Instant::now());
        assert!(!changes.status);
        assert_eq!(state.status(), "Paused");
    }

    #[test]
    fn a_change_asked_for_is_signaled_once() {
        let t0 = Instant::now();
        let mut state = State::default();
        state.expect(|np| np.shuffle = true);
        assert!(state.now_playing().is_none());
        state.update(np(1, PlaybackStatus::Paused, 0.0), t0);
        state.expect(|np| np.shuffle = true);
        assert!(state.now_playing().is_some_and(|np| np.shuffle));
        // The player did it: nothing left to signal.
        let done = NowPlaying {
            shuffle: true,
            ..np(1, PlaybackStatus::Paused, 0.0)
        };
        assert_eq!(state.update(done, t0), Changes::default());
        // It did not: the real value is signaled.
        state.expect(|np| np.shuffle = false);
        let kept = NowPlaying {
            shuffle: true,
            ..np(1, PlaybackStatus::Paused, 0.0)
        };
        assert!(state.update(kept, t0).shuffle);
    }

    #[test]
    fn stopped_without_media() {
        let mut state = State::default();
        let stopped = NowPlaying {
            media: None,
            status: PlaybackStatus::Stopped,
            has_next: false,
            has_previous: false,
            ..np(1, PlaybackStatus::Stopped, 0.0)
        };
        state.update(stopped, Instant::now());
        assert_eq!(state.metadata(), None);
        assert!(!state.can_play() && !state.can_seek() && !state.can_go_next());
        assert_eq!(state.position(Instant::now()), 0.0);
        assert!(state.seek(5_000_000, Instant::now()).is_none());
    }

    #[test]
    fn seek_is_relative_and_bounded() {
        let t0 = Instant::now();
        let mut state = State::default();
        state.update(np(1, PlaybackStatus::Paused, 100.0), t0);
        assert_eq!(state.seek(10_000_000, t0), Some(Jump::To(110.0)));
        assert_eq!(state.seek(-500_000_000, t0), Some(Jump::To(0.0)));
        assert_eq!(state.seek(400_000_000, t0), Some(Jump::Next));
    }

    #[test]
    fn set_position_checks_track_and_range() {
        let mut state = State::default();
        state.update(np(7, PlaybackStatus::Playing, 0.0), Instant::now());
        let path = track_path(7);
        assert_eq!(state.set_position(&path, 60_000_000), Some(Jump::To(60.0)));
        assert!(state.set_position(&track_path(8), 60_000_000).is_none());
        assert!(state.set_position(&path, -1).is_none());
        assert!(state.set_position(&path, 500_000_000).is_none());
    }

    #[test]
    fn loop_and_volume_mappings() {
        for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
            assert_eq!(parse_loop_status(loop_status(repeat)), Some(repeat));
        }
        assert_eq!(parse_loop_status("Album"), None);
        assert_eq!(volume_level(0.5), 50);
        assert_eq!(volume_level(1.7), 100);
        assert_eq!(volume_level(-0.2), 0);
        assert_eq!(volume_level(f64::NAN), 0);
    }
}
