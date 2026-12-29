//! macOS (#371): media keys, and what is playing in Control Center, on the lock screen and on
//! headphones ("Now Playing").
//!
//! Here, what to send and when: pure logic, compiled everywhere for its tests. `apple.rs` talks to
//! the MediaPlayer framework, on the main thread. macOS moves the position on by itself during
//! playback: it is only told of changes and jumps.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(target_os = "macos")]
mod apple;

use std::time::Instant;

use super::{MediaInfo, NowPlaying, PlaybackStatus};

/// Tolerated gap between the received position and the expected one before treating it as a jump.
const SEEK_TOLERANCE: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Stopped,
    Paused,
    Playing,
}

/// What macOS is told.
#[derive(Debug, Clone, PartialEq)]
struct View {
    media: Option<MediaInfo>,
    state: State,
    /// Seconds.
    position: f64,
    has_next: bool,
    has_previous: bool,
}

impl View {
    /// Position `elapsed` seconds after this view was sent.
    fn position_after(&self, elapsed: f64) -> f64 {
        match self.state {
            State::Playing => self.position + elapsed,
            State::Paused | State::Stopped => self.position,
        }
    }

    /// Same, as given to macOS: not past the end of the track, when its duration is known.
    fn shown_position(&self, elapsed: f64) -> f64 {
        let position = self.position_after(elapsed).max(0.0);
        match &self.media {
            Some(media) if media.duration > 0.0 => position.min(media.duration),
            _ => position,
        }
    }

    /// Whether a jump in the track makes sense: something plays, and its length is known.
    fn seekable(&self) -> bool {
        self.media
            .as_ref()
            .is_some_and(|media| media.duration > 0.0)
    }
}

/// Last view sent, and when.
#[derive(Default)]
struct Tracker {
    last: Option<(View, Instant)>,
}

impl Tracker {
    /// The view to send, or `None` if what macOS shows is still right.
    fn next(&mut self, np: &NowPlaying, now: Instant) -> Option<View> {
        let last = self.last.as_ref();
        let view = View {
            media: np.media.clone(),
            state: match np.status {
                PlaybackStatus::Stopped => State::Stopped,
                PlaybackStatus::Paused => State::Paused,
                PlaybackStatus::Playing => State::Playing,
                // Loading, buffering: does not exist there. As before it, so that the button does not
                // blink between two tracks.
                PlaybackStatus::Changing => last.map_or(State::Paused, |(view, _)| view.state),
            },
            position: np.position,
            has_next: np.has_next,
            has_previous: np.has_previous,
        };
        let same = last.is_some_and(|(shown, at)| {
            let expected = shown.position_after(now.saturating_duration_since(*at).as_secs_f64());
            (view.position - expected).abs() <= SEEK_TOLERANCE
                && View {
                    position: shown.position,
                    ..view.clone()
                } == *shown
        });
        if same {
            return None;
        }
        self.last = Some((view.clone(), now));
        Some(view)
    }
}

#[cfg(target_os = "macos")]
pub use handle::{MediaCenterHandle, start};

#[cfg(target_os = "macos")]
mod handle {
    use std::sync::Mutex;
    use std::time::Instant;

    use tauri::AppHandle;
    use tokio::sync::mpsc;

    use super::{Tracker, apple};
    use crate::integrations::NowPlaying;
    use crate::player::Cmd;

    pub struct MediaCenterHandle {
        app: AppHandle,
        tracker: Mutex<Tracker>,
    }

    /// From `setup`, on the main thread.
    pub fn start(app: AppHandle, player: &mpsc::Sender<Cmd>) -> MediaCenterHandle {
        apple::listen(player);
        MediaCenterHandle {
            app,
            tracker: Mutex::default(),
        }
    }

    impl MediaCenterHandle {
        pub fn update(&self, np: &NowPlaying) {
            let Some(view) = self
                .tracker
                .lock()
                .ok()
                .and_then(|mut tracker| tracker.next(np, Instant::now()))
            else {
                return;
            };
            // Does not wait: this is the player's task.
            let app = self.app.clone();
            if let Err(e) = self.app.run_on_main_thread(move || apple::show(&app, view)) {
                tracing::warn!("Now Playing: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::player::Repeat;

    fn playing(position: f64) -> NowPlaying {
        NowPlaying {
            media: Some(MediaInfo {
                track_id: 1,
                title: "Time".into(),
                artist: "A".into(),
                album: "Inception".into(),
                cover_url: None,
                duration: 276.0,
            }),
            status: PlaybackStatus::Playing,
            position,
            has_next: true,
            has_previous: true,
            shuffle: false,
            repeat: Repeat::Off,
            volume: 1.0,
        }
    }

    #[test]
    fn position_alone_is_not_sent_again() {
        let start = Instant::now();
        let mut tracker = Tracker::default();
        let first = tracker.next(&playing(10.0), start).unwrap();
        assert_eq!((first.state, first.position), (State::Playing, 10.0));
        let later = start + Duration::from_secs(60);
        assert_eq!(tracker.next(&playing(70.4), later), None);
        // What macOS does not show.
        let mut np = playing(70.4);
        np.volume = 0.2;
        np.shuffle = true;
        assert_eq!(tracker.next(&np, later), None);
    }

    #[test]
    fn jumps_and_changes_are_sent() {
        let start = Instant::now();
        let mut tracker = Tracker::default();
        tracker.next(&playing(10.0), start);
        assert_eq!(
            tracker.next(&playing(100.0), start).unwrap().position,
            100.0
        );
        let mut np = playing(100.0);
        np.has_next = false;
        assert!(!tracker.next(&np, start).unwrap().has_next);
        np.media.as_mut().unwrap().track_id = 2;
        assert!(tracker.next(&np, start).is_some());
    }

    #[test]
    fn position_stays_within_the_track() {
        let start = Instant::now();
        let mut view = Tracker::default().next(&playing(270.0), start).unwrap();
        assert_eq!(view.shown_position(4.0), 274.0);
        assert_eq!(view.shown_position(10.0), 276.0);
        assert!(view.seekable());
        view.media.as_mut().unwrap().duration = 0.0;
        assert_eq!(view.shown_position(10.0), 280.0);
        assert!(!view.seekable());
        view.media = None;
        assert!(!view.seekable());
    }

    #[test]
    fn a_paused_track_stays_where_it_is() {
        let start = Instant::now();
        let mut tracker = Tracker::default();
        tracker.next(&playing(10.0), start);
        let mut np = playing(10.0);
        np.status = PlaybackStatus::Paused;
        assert_eq!(tracker.next(&np, start).unwrap().state, State::Paused);
        let later = start + Duration::from_secs(600);
        assert_eq!(tracker.next(&np, later), None);
    }

    #[test]
    fn loading_keeps_the_button_as_it_was() {
        let start = Instant::now();
        let mut np = playing(0.0);
        np.status = PlaybackStatus::Changing;
        let mut tracker = Tracker::default();
        assert_eq!(tracker.next(&np, start).unwrap().state, State::Paused);
        tracker.next(&playing(0.0), start);
        // Next track, still loading.
        np.media.as_mut().unwrap().track_id = 2;
        assert_eq!(tracker.next(&np, start).unwrap().state, State::Playing);
    }
}
