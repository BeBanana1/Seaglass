//! Contract between the player actor and the engine that decodes the sound: mpv on desktop,
//! Media3 on Android (gitea#24, `media3.rs`).
//!
//! The engine holds a **window of at most 2 entries**: the current track (0) and the
//! preloaded next one (1). The actor decides everything (queue, preload, errors); the
//! engine runs semantic operations (`Op`) and reports events (`Event`), knowing nothing
//! of TIDAL or the queue.
//!
//! The output device (`AudioDevice`) and the cache size (`CacheSize`) stay defined in
//! `mpv`: they are desktop settings, to revisit with the Android engine.

// On Android, Media3 has no device to choose nor list to report, and no exclusive
// mode: `End::OutputFailed`, `Event::Devices`, `Event::DeviceFormat` and
// `Event::ExclusiveRefused` are not built there.
#![cfg_attr(mobile, allow(dead_code))]

use serde::{Deserialize, Serialize};

use std::sync::Arc;

use crate::integrations::MediaInfo;
use crate::mpv::{AudioDevice, CacheSize};
use crate::player::eq::EqProfile;

/// A file's filters: normalization gain (gitea#82) then equalizer (gitea#428), in that
/// order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filters {
    pub gain: Option<f64>,
    pub eq: Option<Arc<EqProfile>>,
}

/// Operation asked of the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Replaces the whole window with `url` (entry 0) from `start` seconds, with its
    /// filters, and starts playback.
    Play {
        url: String,
        start: f64,
        filters: Filters,
    },
    /// Preloads `url` as entry 1 for a gapless transition, with its own filters (the
    /// current track keeps its own). `media`: what the system shows once it plays, for Media3,
    /// whose notification follows the entry before the actor hears of the transition (#451);
    /// `None` when it must stay hidden.
    Preload {
        url: String,
        filters: Filters,
        media: Option<MediaInfo>,
    },
    /// Removes the preloaded track (the queue changed).
    RemoveNext,
    /// Forgets the finished track after `Event::Advanced`: the window is one entry again.
    DropPrevious,
    /// Stops playback and empties the window.
    Stop,
    /// Silences playback while the current track, loaded no more, is still the one shown: lost
    /// connection, or Pause during a load. An `Op::Play` follows, on its own or when the user
    /// asks (`paused`). Same as `Stop` for mpv; Media3 keeps one entry, at `position`, because
    /// Android's notification and foreground service go away with the last one (#418).
    Interrupt {
        paused: bool,
        position: f64,
    },
    TogglePause,
    SetPaused(bool),
    /// Absolute seek, in seconds.
    Seek(f64),
    /// Loops the current track (repeat One), without a reload.
    LoopCurrent(bool),
    /// Software volume 0–100 (100 = unity gain) and mute.
    Volume {
        level: u8,
        muted: bool,
    },
    CacheSize(CacheSize),
    /// New filters for the current track only (normalization or equalizer changed).
    CurrentFilters(Filters),
    /// Same, with gains that follow an equalizer slider (#364). `CurrentFilters` comes on
    /// release: what would cut the sound can wait for it.
    PreviewFilters(Filters),
    /// Output device identifier (`auto` = system default).
    OutputDevice(String),
    /// Exclusive mode (gitea#245, #371): the engine reopens the output without interrupting the
    /// track.
    Exclusive(bool),
}

/// Decoded format sent to the output (mpv's `audio-params`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct AudioParams {
    pub format: String,
    pub samplerate: u32,
    #[serde(rename(deserialize = "channel-count"))]
    pub channel_count: u32,
}

/// End of a file that matters to the actor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// End of the file. Natural, or a stream cut by the network that the engine played up
    /// to what it had: mpv reports a cut as an `eof` (#238), the actor compares the position
    /// with the duration.
    Eof,
    /// The output device could not open: fallback, not a stream error (gitea#79).
    OutputFailed,
    /// Unreadable stream (expired URL, network…), with the engine's detail.
    Error(Option<String>),
    /// The stream's connection was lost and the engine gave up on it (Media3's network
    /// codes): the track itself is fine, it is loaded again later (#238). Not built on
    /// desktop, where mpv reports a cut as an `Eof`.
    #[cfg_attr(desktop, allow(dead_code))]
    Network(Option<String>),
}

/// Engine event, already translated.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Position(Option<f64>),
    /// Position (seconds) up to which the current track is already in memory (gitea#453): mpv's
    /// demuxer cache, Media3's `bufferedPosition`. Nothing on disk.
    Cached(Option<f64>),
    /// `Position` and `Cached` read together (Media3): applied in one go, otherwise the second
    /// one falls within the actor's limit on time updates and waits for its next wake-up (#311).
    #[cfg_attr(desktop, allow(dead_code))]
    Progress {
        position: Option<f64>,
        cached: Option<f64>,
    },
    Duration(Option<f64>),
    Paused(bool),
    /// Playing, without sound for now: waiting for data or, on Android, interrupted for a moment
    /// by another app (a call, the assistant, #420).
    Buffering(bool),
    /// `None` between two files: no effect on the display (gitea#12).
    Format(Option<AudioParams>),
    /// Format actually written to the output (gitea#245): Windows mix in shared mode, format
    /// opened on the device in exclusive mode. `None` while reopening.
    DeviceFormat(Option<AudioParams>),
    /// Output driver (`wasapi`…).
    Driver(Option<String>),
    Idle(bool),
    /// The engine moved to the preloaded entry, gaplessly.
    Advanced,
    /// The engine started opening a new file (mpv's `start-file`, after the replaced file's
    /// `end-file`), with its entry/play id when the engine assigns one: what follows belongs
    /// to it (#269).
    Started(Option<i64>),
    /// File opened and decodable.
    Loaded,
    Ended(End),
    /// macOS (#371): the output opened, but another app holds the device. The track moves on and
    /// nothing is heard. Elsewhere, it does not open: `End::OutputFailed`.
    ExclusiveRefused,
    /// Known output devices, sent again on plugging (gitea#79).
    Devices(Vec<AudioDevice>),
    /// macOS (#547): another default output device, which `Devices` does not tell when the list
    /// stays the same.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    DefaultDevice,
    /// Android 14+ (#549): USB DAC bit-perfect state when the AudioTrack opens or switches.
    #[cfg_attr(desktop, allow(dead_code))]
    UsbBitPerfect {
        active: bool,
        device: Option<String>,
        format: Option<AudioParams>,
    },
    /// The engine stopped (process ended or crashed).
    Stopped,
}

/// What an engine must be able to do. Returns an optional entry/play id for `Op::Play`.
/// An error is an already translated message, shown as a toast by the actor.
pub(crate) trait Engine {
    async fn apply(&self, op: Op) -> Result<Option<i64>, String>;
}

/// End-to-end tests (#111): a fake engine, no mpv.
#[cfg(all(desktop, feature = "e2e", not(test)))]
pub use crate::e2e::engine::{FakeEngine as ActiveEngine, Launch};
#[cfg(mobile)]
pub use crate::media3::{Launch, Media3Engine as ActiveEngine};
#[cfg(all(desktop, not(feature = "e2e"), not(test)))]
pub use crate::mpv::engine::{Launch, MpvEngine as ActiveEngine};

/// Unit tests of the player actor: an engine that notes what it is asked and says nothing.
#[cfg(all(desktop, test))]
pub use crate::player::tests::engine::{Launch, SilentEngine as ActiveEngine};

/// Engine problem to show as a banner after a failed launch or a stop (gitea#92).
pub fn diagnose() -> Option<crate::mpv::MpvIssue> {
    #[cfg(desktop)]
    return Some(crate::mpv::MpvIssue::diagnose());
    #[cfg(mobile)]
    None
}
