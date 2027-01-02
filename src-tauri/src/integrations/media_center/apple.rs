//! MediaPlayer framework: `MPRemoteCommandCenter` (media keys, buttons of Control Center) and
//! `MPNowPlayingInfoCenter` (what is playing). Everything runs on the main thread.
//!
//! Also holds off App Nap during playback: macOS slows down an app whose window is hidden and that
//! makes no sound, and the sound comes from mpv, another process. The next track would load late.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, class, msg_send};
use objc2_foundation::{
    NSActivityOptions, NSData, NSMutableDictionary, NSNumber, NSProcessInfo, NSSize, NSString,
    ns_string,
};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPMediaItemArtwork, MPMediaItemPropertyAlbumTitle,
    MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork, MPMediaItemPropertyPlaybackDuration,
    MPMediaItemPropertyTitle, MPNowPlayingInfoCenter, MPNowPlayingInfoMediaType,
    MPNowPlayingInfoPropertyElapsedPlaybackTime, MPNowPlayingInfoPropertyMediaType,
    MPNowPlayingInfoPropertyPlaybackRate, MPNowPlayingPlaybackState, MPRemoteCommand,
    MPRemoteCommandCenter, MPRemoteCommandEvent, MPRemoteCommandHandlerStatus,
};
use tauri::AppHandle;
use tokio::sync::mpsc;

use super::{State, View};
use crate::integrations::http_client;
use crate::player::Cmd;

thread_local! {
    /// Only used on the main thread: Apple's objects do not travel between threads.
    static SESSION: RefCell<Session> = RefCell::default();
}

/// Far above a real cover (about 200 kB): not a reason to fill the memory.
const MAX_COVER: usize = 8 * 1024 * 1024;

/// Cover of the track shown.
struct Cover {
    url: String,
    /// Its download, among those of the session: back to the same cover, the failure of the one
    /// before must not count for the one on its way (#459).
    download: u64,
    /// Once received.
    image: Option<Retained<MPMediaItemArtwork>>,
}

#[derive(Default)]
struct Session {
    shown: Option<(View, Instant)>,
    cover: Option<Cover>,
    /// Downloads asked for so far.
    downloads: u64,
    /// Held during playback: no App Nap.
    activity: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

/// Media keys and buttons, sent to the player.
pub fn listen(player: &mpsc::Sender<Cmd>) {
    // SAFETY: plain getters of the shared center, on the main thread.
    unsafe {
        let center = MPRemoteCommandCenter::sharedCommandCenter();
        on(&center.playCommand(), player, |_| {
            Some(Cmd::SetPaused(false))
        });
        on(&center.pauseCommand(), player, |_| {
            Some(Cmd::SetPaused(true))
        });
        on(&center.togglePlayPauseCommand(), player, |_| {
            Some(Cmd::TogglePause)
        });
        on(&center.nextTrackCommand(), player, |_| Some(Cmd::Next));
        on(&center.previousTrackCommand(), player, |_| {
            Some(Cmd::Previous)
        });
        on(&center.changePlaybackPositionCommand(), player, |event| {
            event
                .downcast_ref::<MPChangePlaybackPositionCommandEvent>()
                .map(|event| Cmd::Seek(event.positionTime()))
        });
    }
}

fn on(
    command: &MPRemoteCommand,
    player: &mpsc::Sender<Cmd>,
    cmd: fn(&MPRemoteCommandEvent) -> Option<Cmd>,
) {
    let player = player.clone();
    let handler = RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| {
        // SAFETY: macOS keeps the event alive during the call.
        let cmd = cmd(unsafe { event.as_ref() });
        // No waiting allowed here, the actor's queue is enough.
        if cmd.is_some_and(|cmd| player.try_send(cmd).is_ok()) {
            MPRemoteCommandHandlerStatus::Success
        } else {
            MPRemoteCommandHandlerStatus::CommandFailed
        }
    });
    // SAFETY: the handler has the documented signature, and the command keeps a copy of it. The
    // returned object is only for removing it, which never happens.
    unsafe { command.addTargetWithHandler(&handler) };
}

pub fn show(app: &AppHandle, view: View) {
    let wanted = SESSION.with_borrow_mut(|session| {
        session.stay_awake(view.state == State::Playing);
        let url = view.media.as_ref().and_then(|m| m.cover_url.clone());
        let wanted = session.wants_cover(url);
        session.shown = Some((view, Instant::now()));
        session.publish();
        wanted
    });
    // The text shows at once, the cover when it arrives.
    if let Some((url, id)) = wanted {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            match download(&url).await {
                Ok(image) => {
                    let _ = app.run_on_main_thread(move || {
                        SESSION.with_borrow_mut(|session| {
                            if session.received(id, &image) {
                                session.publish();
                            }
                        });
                    });
                }
                Err(e) => {
                    tracing::debug!("Now Playing: cover ignored ({e})");
                    let _ = app.run_on_main_thread(move || {
                        SESSION.with_borrow_mut(|session| session.download_failed(id));
                    });
                }
            }
        });
    }
}

async fn download(url: &str) -> Result<Vec<u8>, String> {
    let text = |e: reqwest::Error| e.to_string();
    let answer = http_client()?.get(url).send().await.map_err(text)?;
    let mut answer = answer.error_for_status().map_err(text)?;
    let too_large = || "too large".to_owned();
    if answer
        .content_length()
        .is_some_and(|n| n > MAX_COVER as u64)
    {
        return Err(too_large());
    }
    // The length may not be announced.
    let mut image = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(text)? {
        if image.len() + chunk.len() > MAX_COVER {
            return Err(too_large());
        }
        image.extend_from_slice(&chunk);
    }
    Ok(image)
}

impl Session {
    /// The track shown now has this cover: the download to start, if it is another one.
    fn wants_cover(&mut self, url: Option<String>) -> Option<(String, u64)> {
        if self.cover.as_ref().map(|cover| &cover.url) == url.as_ref() {
            return None;
        }
        self.cover = None;
        let url = url?;
        self.downloads += 1;
        self.cover = Some(Cover {
            url: url.clone(),
            download: self.downloads,
            image: None,
        });
        Some((url, self.downloads))
    }

    /// Whether the image is the one to show: with another track since then, its own cover is on its
    /// way.
    fn received(&mut self, download: u64, image: &[u8]) -> bool {
        match &mut self.cover {
            Some(cover) if cover.download == download => {
                cover.image = artwork(image);
                true
            }
            _ => false,
        }
    }

    /// The next change shown (track, pause, jump) asks for it again, instead of going without a
    /// cover until another album (#430).
    fn download_failed(&mut self, download: u64) {
        self.cover.take_if(|cover| cover.download == download);
    }

    fn publish(&self) {
        let Some((view, at)) = &self.shown else {
            return;
        };
        // SAFETY: the values have the types documented for each key, and every call is on the main
        // thread.
        unsafe {
            let center = MPNowPlayingInfoCenter::defaultCenter();
            let info = view.media.as_ref().map(|media| {
                let info = NSMutableDictionary::<NSString, AnyObject>::new();
                info.insert(MPMediaItemPropertyTitle, &*NSString::from_str(&media.title));
                info.insert(
                    MPMediaItemPropertyArtist,
                    &*NSString::from_str(&media.artist),
                );
                info.insert(
                    MPMediaItemPropertyAlbumTitle,
                    &*NSString::from_str(&media.album),
                );
                info.insert(
                    MPMediaItemPropertyPlaybackDuration,
                    &*NSNumber::new_f64(media.duration),
                );
                info.insert(
                    MPNowPlayingInfoPropertyMediaType,
                    &*NSNumber::new_usize(MPNowPlayingInfoMediaType::Audio.0),
                );
                info.insert(
                    MPNowPlayingInfoPropertyElapsedPlaybackTime,
                    &*NSNumber::new_f64(view.shown_position(at.elapsed().as_secs_f64())),
                );
                let rate = if view.state == State::Playing {
                    1.0
                } else {
                    0.0
                };
                info.insert(
                    MPNowPlayingInfoPropertyPlaybackRate,
                    &*NSNumber::new_f64(rate),
                );
                if let Some(image) = self.cover.as_ref().and_then(|cover| cover.image.as_ref()) {
                    info.insert(MPMediaItemPropertyArtwork, &**image);
                }
                info
            });
            center.setNowPlayingInfo(info.as_deref().map(|info| &**info));
            // Needed on macOS, which has no audio session to tell who is playing.
            center.setPlaybackState(match view.state {
                State::Stopped => MPNowPlayingPlaybackState::Stopped,
                State::Paused => MPNowPlayingPlaybackState::Paused,
                State::Playing => MPNowPlayingPlaybackState::Playing,
            });
            let commands = MPRemoteCommandCenter::sharedCommandCenter();
            commands.nextTrackCommand().setEnabled(view.has_next);
            commands
                .previousTrackCommand()
                .setEnabled(view.has_previous);
            commands
                .changePlaybackPositionCommand()
                .setEnabled(view.seekable());
        }
    }

    /// The Mac may still go to sleep: its audio system already prevents it while sound comes out.
    fn stay_awake(&mut self, playing: bool) {
        let process = NSProcessInfo::processInfo();
        match (playing, self.activity.take()) {
            (true, None) => {
                self.activity = Some(process.beginActivityWithOptions_reason(
                    NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                    ns_string!("Playing music"),
                ));
            }
            (true, held) => self.activity = held,
            // SAFETY: object returned by `beginActivityWithOptions`, ended once.
            (false, Some(activity)) => unsafe { process.endActivity(&activity) },
            (false, None) => {}
        }
    }
}

fn decode(data: &NSData) -> Option<Retained<AnyObject>> {
    // `NSImage` by name: `objc2-app-kit` would be one more dependency for a single class.
    // SAFETY: documented signatures.
    unsafe {
        let image: Allocated<AnyObject> = msg_send![class!(NSImage), alloc];
        msg_send![image, initWithData: data]
    }
}

/// Said this way round, a size that is not a number is refused too.
fn drawable(size: NSSize) -> bool {
    let side = |side: f64| side > 0.0 && side.is_finite();
    side(size.width) && side(size.height)
}

/// `None` if the bytes are not an image, or if macOS does not want it.
fn artwork(image: &[u8]) -> Option<Retained<MPMediaItemArtwork>> {
    let data = NSData::with_bytes(image);
    let image = decode(&data)?;
    // SAFETY: documented signatures. macOS may call the block from any thread, several at once, and
    // an `NSImage` must not be drawn by two of them: each call decodes its own from the bytes, which
    // never change (#536). Autoreleased, as Objective-C expects.
    unsafe {
        let size: NSSize = msg_send![&*image, size];
        if !drawable(size) {
            return None;
        }
        let handler = RcBlock::new(move |_: NSSize| {
            // Decoded once above: the same bytes decode again.
            decode(&data).map_or(std::ptr::null_mut(), Retained::autorelease_return)
        });
        msg_send![
            MPMediaItemArtwork::alloc(),
            initWithBoundsSize: size,
            requestHandler: &*handler
        ]
    }
}

/// Run by the `macos` CI job. In a debug build, objc2 also checks the signature of every message sent.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::MediaInfo;

    const IMAGE: &[u8] = include_bytes!("../../../icons/128x128.png");

    fn view(state: State) -> View {
        View {
            media: Some(MediaInfo {
                track_id: 1,
                title: "Time (Live)".into(),
                artist: "A, B".into(),
                album: "Inception".into(),
                cover_url: None,
                duration: 276.0,
            }),
            state,
            position: 12.0,
            has_next: false,
            has_previous: true,
        }
    }

    #[test]
    fn cover_is_handed_to_macos() {
        assert!(artwork(b"not an image").is_none());
        let cover = artwork(IMAGE).unwrap();
        // SAFETY: documented signature.
        let image: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*cover, imageWithSize: NSSize::new(64.0, 64.0)] };
        assert!(image.is_some());
    }

    #[test]
    fn a_size_that_cannot_be_drawn_is_refused() {
        assert!(drawable(NSSize::new(640.0, 640.0)));
        for side in [0.0, f64::NAN, f64::INFINITY] {
            assert!(!drawable(NSSize::new(side, 640.0)));
            assert!(!drawable(NSSize::new(640.0, side)));
        }
    }

    #[test]
    fn a_late_download_leaves_the_newer_one_alone() {
        let mut session = Session::default();
        let (_, first) = session.wants_cover(Some("a".into())).unwrap();
        assert!(session.wants_cover(Some("a".into())).is_none());
        let (_, other) = session.wants_cover(Some("b".into())).unwrap();
        let (_, again) = session.wants_cover(Some("a".into())).unwrap();
        session.download_failed(first);
        assert!(!session.received(other, IMAGE));
        assert!(session.received(again, IMAGE));
        assert!(session.cover.as_ref().unwrap().image.is_some());
        // Its own failure: asked for again.
        session.download_failed(again);
        assert!(session.wants_cover(Some("a".into())).is_some());
        assert!(session.wants_cover(None).is_none());
        assert!(session.cover.is_none());
    }

    #[test]
    fn what_is_playing_reads_back() {
        let (player, _commands) = mpsc::channel(1);
        listen(&player);
        let mut session = Session {
            shown: Some((view(State::Playing), Instant::now())),
            ..Session::default()
        };
        let (_, cover) = session.wants_cover(Some("a".into())).unwrap();
        assert!(session.received(cover, IMAGE));
        session.stay_awake(true);
        session.stay_awake(true);
        assert!(session.activity.is_some());
        session.publish();
        // SAFETY: plain getters.
        let (title, state, next, previous, position) = unsafe {
            let center = MPNowPlayingInfoCenter::defaultCenter();
            let info = center.nowPlayingInfo().unwrap();
            let commands = MPRemoteCommandCenter::sharedCommandCenter();
            (
                info.objectForKey(MPMediaItemPropertyTitle).unwrap(),
                center.playbackState(),
                commands.nextTrackCommand().isEnabled(),
                commands.previousTrackCommand().isEnabled(),
                commands.changePlaybackPositionCommand().isEnabled(),
            )
        };
        let title = title.downcast_ref::<NSString>().unwrap().to_string();
        assert_eq!(title, "Time (Live)");
        assert_eq!(state, MPNowPlayingPlaybackState::Playing);
        assert_eq!((next, previous, position), (false, true, true));
        session.stay_awake(false);
        assert!(session.activity.is_none());
    }
}
