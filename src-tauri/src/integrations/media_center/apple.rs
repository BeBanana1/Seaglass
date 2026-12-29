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

#[derive(Default)]
struct Session {
    shown: Option<(View, Instant)>,
    /// Address of the track's cover, then the image once received.
    cover: Option<(String, Option<Retained<MPMediaItemArtwork>>)>,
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
        let new = session.cover.as_ref().map(|(shown, _)| shown) != url.as_ref();
        if new {
            session.cover = url.clone().map(|url| (url, None));
        }
        session.shown = Some((view, Instant::now()));
        session.publish();
        url.filter(|_| new)
    });
    // The text shows at once, the cover when it arrives.
    if let Some(url) = wanted {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            match download(&url).await {
                Ok(image) => {
                    let _ = app.run_on_main_thread(move || set_cover(&url, &image));
                }
                Err(e) => {
                    tracing::debug!("Now Playing: cover ignored ({e})");
                    let _ = app.run_on_main_thread(move || forget_cover(&url));
                }
            }
        });
    }
}

async fn download(url: &str) -> Result<Vec<u8>, String> {
    let get = async |http: reqwest::Client| {
        let answer = http.get(url).send().await?.error_for_status()?;
        answer.bytes().await
    };
    let image = get(http_client()?).await;
    Ok(image.map_err(|e| e.to_string())?.to_vec())
}

fn set_cover(url: &str, image: &[u8]) {
    SESSION.with_borrow_mut(|session| {
        // Another track since then: its own cover is on its way.
        if let Some((shown, cover)) = &mut session.cover
            && shown == url
        {
            *cover = artwork(image);
            session.publish();
        }
    });
}

/// Its download failed: the next change shown (track, pause, jump) asks for it again, instead of
/// going without a cover until another album (#430).
fn forget_cover(url: &str) {
    SESSION.with_borrow_mut(|session| {
        if let Some((shown, None)) = &session.cover
            && shown == url
        {
            session.cover = None;
        }
    });
}

impl Session {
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
                if let Some((_, Some(cover))) = &self.cover {
                    info.insert(MPMediaItemPropertyArtwork, &**cover);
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

/// `None` if the bytes are not an image.
fn artwork(image: &[u8]) -> Option<Retained<MPMediaItemArtwork>> {
    let data = NSData::with_bytes(image);
    // `NSImage` by name: `objc2-app-kit` would be one more dependency for a single class.
    // SAFETY: documented signatures. `NSImage` can be read from any thread, and each call of the block
    // hands out a reference of its own (autoreleased, as Objective-C expects): macOS may still be
    // reading the image when the next cover replaces this one.
    unsafe {
        let image: Allocated<AnyObject> = msg_send![class!(NSImage), alloc];
        let image: Option<Retained<AnyObject>> = msg_send![image, initWithData: &*data];
        let image = image?;
        let size: NSSize = msg_send![&*image, size];
        let handler = RcBlock::new(move |_: NSSize| Retained::autorelease_return(image.clone()));
        Some(msg_send![
            MPMediaItemArtwork::alloc(),
            initWithBoundsSize: size,
            requestHandler: &*handler
        ])
    }
}

/// Run by the `macos` CI job. In a debug build, objc2 also checks the signature of every message sent.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::MediaInfo;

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
        let cover = artwork(include_bytes!("../../../icons/128x128.png")).unwrap();
        // SAFETY: documented signature.
        let image: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*cover, imageWithSize: NSSize::new(64.0, 64.0)] };
        assert!(image.is_some());
    }

    #[test]
    fn what_is_playing_reads_back() {
        let (player, _commands) = mpsc::channel(1);
        listen(&player);
        let mut session = Session {
            shown: Some((view(State::Playing), Instant::now())),
            cover: Some((
                String::new(),
                artwork(include_bytes!("../../../icons/128x128.png")),
            )),
            activity: None,
        };
        session.stay_awake(true);
        session.stay_awake(true);
        assert!(session.activity.is_some());
        session.publish();
        // SAFETY: plain getters.
        let (title, state, next, previous) = unsafe {
            let center = MPNowPlayingInfoCenter::defaultCenter();
            let info = center.nowPlayingInfo().unwrap();
            let commands = MPRemoteCommandCenter::sharedCommandCenter();
            (
                info.objectForKey(MPMediaItemPropertyTitle).unwrap(),
                center.playbackState(),
                commands.nextTrackCommand().isEnabled(),
                commands.previousTrackCommand().isEnabled(),
            )
        };
        let title = title.downcast_ref::<NSString>().unwrap().to_string();
        assert_eq!(title, "Time (Live)");
        assert_eq!(state, MPNowPlayingPlaybackState::Playing);
        assert_eq!((next, previous), (false, true));
        session.stay_awake(false);
        assert!(session.activity.is_none());
    }
}
