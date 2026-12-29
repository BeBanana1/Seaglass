//! System Media Transport Controls: keyboard media keys, the Windows media flyout and the lock
//! screen.
//!
//! The WinRT objects live on a dedicated thread (MTA); the actor sends it `NowPlaying`s and the
//! thread only touches SMTC when something changed.

use std::sync::{Arc, Condvar, Mutex, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::{
    ISystemMediaTransportControlsInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
};
use windows::core::{HSTRING, Ref, factory};

use super::{MediaInfo, NowPlaying, PlaybackStatus};
use crate::player::Cmd;

/// Periodic update of the position Windows shows during playback.
const TIMELINE_INTERVAL: Duration = Duration::from_secs(5);
/// Tolerated gap before treating a change as a jump (seek).
const SEEK_TOLERANCE: f64 = 1.5;

struct SmtcSlot {
    pending: Option<NowPlaying>,
    closed: bool,
}

pub struct SmtcHandle {
    slot: Arc<(Mutex<SmtcSlot>, Condvar)>,
}

impl Drop for SmtcHandle {
    fn drop(&mut self) {
        if let Ok(mut s) = self.slot.0.lock() {
            s.closed = true;
            self.slot.1.notify_one();
        }
    }
}

impl SmtcHandle {
    pub fn update(&self, state: NowPlaying) {
        if let Ok(mut s) = self.slot.0.lock() {
            s.pending = Some(state);
            self.slot.1.notify_one();
        }
    }
}

struct RoInitGuard(bool);

impl Drop for RoInitGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: paired with a successful `RoInitialize` on this thread.
            unsafe { RoUninitialize() };
        }
    }
}

/// Attaches SMTC to the window `hwnd` (raw handle value).
pub fn start(hwnd: isize, player: mpsc::Sender<Cmd>) -> Result<SmtcHandle, String> {
    let slot = Arc::new((
        Mutex::new(SmtcSlot {
            pending: None,
            closed: false,
        }),
        Condvar::new(),
    ));
    let worker = Arc::clone(&slot);
    let (ready_tx, ready_rx) = std_mpsc::channel();
    std::thread::Builder::new()
        .name("smtc".into())
        .spawn(move || {
            // SAFETY: WinRT initialization for this MTA worker thread.
            let _ro = RoInitGuard(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok());
            match Session::new(hwnd, player) {
                Ok(mut session) => {
                    let _ = ready_tx.send(Ok(()));
                    loop {
                        let next = {
                            let Ok(mut guard) = worker.0.lock() else {
                                break;
                            };
                            while guard.pending.is_none() && !guard.closed {
                                guard = match worker.1.wait(guard) {
                                    Ok(g) => g,
                                    Err(_) => return,
                                };
                            }
                            if guard.closed && guard.pending.is_none() {
                                break;
                            }
                            guard.pending.take()
                        };
                        if let Some(state) = next
                            && let Err(e) = session.apply(&state)
                        {
                            tracing::warn!("SMTC : {e}");
                        }
                    }
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
    ready_rx
        .recv()
        .map_err(|_| "SMTC thread stopped".to_owned())??;
    Ok(SmtcHandle { slot })
}

struct Session {
    smtc: SystemMediaTransportControls,
    last: Option<NowPlaying>,
    timeline_at: Option<(Instant, f64)>,
}

impl Session {
    fn new(hwnd: isize, player: mpsc::Sender<Cmd>) -> windows::core::Result<Self> {
        let interop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: the worker thread has initialized WinRT (`RoInitialize`), and `smtc::start`
        // blocks on `ready_rx.recv()` during `setup`, so the main window's `hwnd` (read from
        // Tauri at startup) is guaranteed alive; a stale handle only returns an error.
        let smtc: SystemMediaTransportControls =
            unsafe { interop.GetForWindow(HWND(hwnd as *mut _)) }?;
        smtc.SetIsEnabled(true)?;
        smtc.SetIsPlayEnabled(true)?;
        smtc.SetIsPauseEnabled(true)?;
        smtc.SetIsStopEnabled(false)?;
        smtc.DisplayUpdater()?.SetType(MediaPlaybackType::Music)?;
        let seeker = player.clone();
        smtc.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_: Ref<SystemMediaTransportControls>,
                  args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
                let position = args.ok()?.RequestedPlaybackPosition()?;
                let _ = seeker.try_send(Cmd::Seek(seconds(position)));
                Ok(())
            },
        ))?;
        smtc.ButtonPressed(&TypedEventHandler::new(
            move |_: Ref<SystemMediaTransportControls>,
                  args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                let cmd = match args.ok()?.Button()? {
                    SystemMediaTransportControlsButton::Play => Some(Cmd::SetPaused(false)),
                    SystemMediaTransportControlsButton::Pause => Some(Cmd::SetPaused(true)),
                    SystemMediaTransportControlsButton::Next => Some(Cmd::Next),
                    SystemMediaTransportControlsButton::Previous => Some(Cmd::Previous),
                    _ => None,
                };
                if let Some(cmd) = cmd {
                    // WinRT thread: no waiting allowed, the actor's queue is enough.
                    let _ = player.try_send(cmd);
                }
                Ok(())
            },
        ))?;
        Ok(Self {
            smtc,
            last: None,
            timeline_at: None,
        })
    }

    fn apply(&mut self, s: &NowPlaying) -> windows::core::Result<()> {
        let last = self.last.as_ref();
        let media_changed = last.map(|l| &l.media) != Some(&s.media);
        let status_changed = last.map(|l| l.status) != Some(s.status);

        if media_changed {
            self.set_media(s.media.as_ref())?;
        }
        if status_changed {
            self.smtc.SetPlaybackStatus(match s.status {
                PlaybackStatus::Stopped => MediaPlaybackStatus::Stopped,
                PlaybackStatus::Changing => MediaPlaybackStatus::Changing,
                PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
                PlaybackStatus::Paused => MediaPlaybackStatus::Paused,
            })?;
        }
        if last.map(|l| (l.has_next, l.has_previous)) != Some((s.has_next, s.has_previous)) {
            self.smtc.SetIsNextEnabled(s.has_next)?;
            self.smtc.SetIsPreviousEnabled(s.has_previous)?;
        }
        if media_changed || status_changed || self.timeline_due(s) {
            self.set_timeline(s)?;
        }
        self.last = Some(s.clone());
        Ok(())
    }

    fn set_media(&self, media: Option<&MediaInfo>) -> windows::core::Result<()> {
        let updater = self.smtc.DisplayUpdater()?;
        let Some(m) = media else {
            // Only what is being prepared is cleared: without `Update`, Windows keeps showing the
            // last track (#459). The type goes too, and stays so: with `Music`, it would show a
            // track without a title.
            updater.ClearAll()?;
            return updater.Update();
        };
        updater.SetType(MediaPlaybackType::Music)?;
        let music = updater.MusicProperties()?;
        music.SetTitle(&HSTRING::from(&m.title))?;
        music.SetArtist(&HSTRING::from(&m.artist))?;
        music.SetAlbumTitle(&HSTRING::from(&m.album))?;
        match &m.cover_url {
            Some(url) => match Uri::CreateUri(&HSTRING::from(url))
                .and_then(|uri| RandomAccessStreamReference::CreateFromUri(&uri))
            {
                Ok(thumb) => updater.SetThumbnail(&thumb)?,
                Err(e) => {
                    tracing::debug!("SMTC cover ignored ({e})");
                    let _ = updater.SetThumbnail(None);
                }
            },
            None => updater.SetThumbnail(None)?,
        }
        updater.Update()
    }

    /// Position to refresh: every 5 s during playback, or after a jump.
    fn timeline_due(&self, s: &NowPlaying) -> bool {
        let Some((at, pos)) = self.timeline_at else {
            return true;
        };
        let elapsed = at.elapsed();
        let expected = if s.status == PlaybackStatus::Playing {
            pos + elapsed.as_secs_f64()
        } else {
            pos
        };
        (s.position - expected).abs() > SEEK_TOLERANCE
            || (s.status == PlaybackStatus::Playing && elapsed >= TIMELINE_INTERVAL)
    }

    fn set_timeline(&mut self, s: &NowPlaying) -> windows::core::Result<()> {
        let duration = s.media.as_ref().map_or(0.0, |m| m.duration);
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(span(0.0))?;
        timeline.SetMinSeekTime(span(0.0))?;
        timeline.SetEndTime(span(duration))?;
        timeline.SetMaxSeekTime(span(duration))?;
        timeline.SetPosition(span(s.position.min(duration)))?;
        self.smtc.UpdateTimelineProperties(&timeline)?;
        self.timeline_at = Some((Instant::now(), s.position));
        Ok(())
    }
}

/// WinRT `TimeSpan`: units of 100 ns.
const UNITS_PER_SECOND: f64 = 10_000_000.0;

fn span(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds.max(0.0) * UNITS_PER_SECOND) as i64,
    }
}

fn seconds(span: TimeSpan) -> f64 {
    (span.Duration as f64 / UNITS_PER_SECOND).max(0.0)
}
