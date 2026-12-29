//! Commands of the player actor (`Cmd`) and destination of a resolved stream (`Slot`).

use tokio::sync::oneshot;

use super::blind::BlindCmd;
use super::handoff::Handoff;
use super::output::AudioDevices;
use super::queue::{Offered, QueuePart, Repeat};
use super::settings::PlaybackSettings;
use super::sleep::SleepRequest;
use super::source::PlaySource;
use super::state::{PlayerState, QueueView};
use crate::integrations::Observers;
use crate::tidal::models::{PlaybackTaken, Stream, StreamFormat, Track, TrackId};

pub enum Cmd {
    PlayTracks {
        ids: Vec<TrackId>,
        start: usize,
        /// `Some(true)`: turns shuffle on and starts on a random track (`start` is ignored).
        /// `Some(false)`: turns shuffle off, as the "Play" buttons do (gitea#526). `None`: keeps
        /// the current mode (a track picked in a list).
        shuffle: Option<bool>,
        /// Album, playlist… the context comes from ("Playing from", gitea#124).
        source: Option<PlaySource>,
    },
    PlayNext(TrackId),
    AddToQueue(TrackId),
    /// Several tracks in the given order: at the head of the manual queue if `next`, else at
    /// the end.
    Enqueue {
        ids: Vec<TrackId>,
        next: bool,
    },
    RemoveFromQueue(usize),
    /// Removes entries from the manual queue by id (Jam guests, gitea#223).
    RemoveFromQueueIds(Vec<TrackId>),
    /// Removes the pending suggestion (#379); ignored if it is no longer this track.
    RemoveSuggestion(TrackId),
    /// Moves an entry of the manual queue (`from` ends up at index `to`).
    MoveInQueue {
        from: usize,
        to: usize,
    },
    /// Clears the manual queue and the rest of the context; the current track goes on.
    ClearQueue,
    /// Another account signed in (#408): stops and empties the queue with its history. Answers
    /// once it is saved.
    ForgetAccount(oneshot::Sender<()>),
    /// Undoes the last "Clear queue" or track removal (gitea#349); answers `false` if the queue
    /// changed since.
    RestoreQueue(oneshot::Sender<bool>),
    /// Plays a queue track as the UI shows it (gitea#167); ignored if it is no longer `id`.
    PlayFromQueue {
        part: QueuePart,
        index: usize,
        id: TrackId,
    },
    Next,
    /// Next, only if `id` is still the current track: the Jam guests voted to skip that one (#457).
    /// Answers whether it was skipped.
    SkipTrack {
        id: TrackId,
        skipped: oneshot::Sender<bool>,
    },
    Previous,
    TogglePause,
    Seek(f64),
    SetShuffle(bool),
    /// Suggested tracks mixed into the list, shuffled or not (#438): a choice for the lists, or for
    /// the album, mix or radio that plays only (#475).
    SetSuggestions(bool),
    SetRepeat(Repeat),
    /// Level 0–100, already checked by the command.
    SetVolume(u8),
    /// One volume step from the level heard (global shortcuts, gitea#413, desktop only).
    #[cfg(desktop)]
    StepVolume(i8),
    SetMuted(bool),
    /// Saved playback settings, applied live (mpv cache size, hi-res edition).
    SetPlaybackSettings(PlaybackSettings),
    /// Gains of a profile's filters while a slider moves (#364), already checked: heard, not
    /// saved. Ignored unless that profile is the one applied.
    PreviewEqGains {
        profile: u32,
        gains: Vec<f64>,
    },
    /// The settings that were to keep those gains could not be saved: back to the saved ones.
    EndEqPreview,
    /// Answer to the banner offering the hi-res edition of the current track (gitea#59).
    AnswerHiresOffer(bool),
    /// Sleep timer (gitea#85), already checked; `None` cancels it.
    SetSleepTimer(Option<SleepRequest>),
    GetState(oneshot::Sender<PlayerState>),
    /// Saves the queue, position and volume at once, on close (gitea#260); the answer goes out
    /// once the write is done. Synchronous channel: awaited from the main thread
    /// (`RunEvent::Exit`) or the updater, outside tokio.
    Flush(std::sync::mpsc::Sender<()>),
    GetQueue(oneshot::Sender<QueueView>),
    /// Handoff to another device (gitea#414): snapshot of the playback, then pause; `None` if
    /// nothing is playing.
    TakeHandoff(oneshot::Sender<Option<Handoff>>),
    /// Resumes a handed-off playback, already checked (`Handoff::received`); answers `false`
    /// if it has no current track.
    ApplyHandoff(Box<Handoff>, oneshot::Sender<bool>),
    /// Full play order, capped (gitea#327).
    GetPlayOrder(usize, oneshot::Sender<Vec<TrackId>>),
    /// Output devices known to mpv, for Settings (gitea#79).
    GetAudioDevices(oneshot::Sender<AudioDevices>),
    /// Explicit play (`false`) or pause (`true`): media keys (SMTC, Android media session)
    /// and Jam guests (gitea#222).
    SetPaused(bool),
    /// Session resumed at launch: plays the restored track if nothing was started in the
    /// meantime (gitea#353).
    ResumeOnLaunch,
    /// Attaches the system integrations (SMTC…), created after the actor.
    /// Boxed: the integration handles would make every command heavier.
    AttachObservers(Box<Observers>),
    /// The backend's language changed: the observers redraw their labels (#269).
    Relabel,
    /// Blind test (gitea#434).
    BlindTest(BlindCmd),
    /// Result of a network resolution (metadata + stream) started by the actor.
    Resolved {
        request: u64,
        slot: Slot,
        result: Result<Box<(Track, Stream)>, Unresolved>,
    },
    /// Time for the pending try after a lost connection, if load request `0` is still the
    /// current one (#238, `network.rs`).
    RetryConnection(u64),
    /// Hi-res edition found for the current track, to offer ("Ask" mode).
    HiresOffer {
        request: u64,
        offer: StreamFormat,
    },
    /// Radio of track `seed`, asked for when the queue runs out (gitea#78).
    RadioResolved {
        request: u64,
        seed: TrackId,
        result: Result<Vec<TrackId>, String>,
    },
    /// Tracks to suggest between those of the list (#379), asked for during `seed`.
    SuggestionsResolved {
        request: u64,
        seed: TrackId,
        result: Result<Offered, String>,
    },
    /// Another client of the account started playing (#35, `takeover.rs`).
    PlaybackTaken(PlaybackTaken),
}

/// Why a resolution failed: the message for the toast, and whether the network is to blame
/// (the track itself may be fine, #238).
#[derive(Debug)]
pub struct Unresolved {
    pub message: String,
    pub network: bool,
}

/// Where a resolved stream goes in the engine window.
#[derive(Debug, Clone, Copy)]
pub enum Slot {
    /// Entry 0, which replaces the window, from `start` seconds.
    Current { start: f64 },
    /// Entry 1, preloaded after it for gapless.
    Next(TrackId),
}
