//! Player actor: the only task that owns the queue, `PlayerState` and the playback engine.
//! Commands are in `command.rs` and routed by `dispatch.rs`; the engine window (gapless,
//! errors) is handled in `playback.rs` and `resolve.rs`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rand::SeedableRng;
use rand::rngs::StdRng;
use tauri::AppHandle;
use tokio::sync::mpsc;

use super::blind::BlindTest;
use super::emit::Outlet;
use super::equalizer::Equalizer;
use super::exclusive::ExclusiveSupport;
use super::listen::ListenTracker;
use super::network::NetworkRetry;
use super::next_slot::NextSlot;
use super::normalize::Normalizer;
use super::output::Output;
use super::playlog::PlayLogTracker;
use super::profiles::{self, Profiles};
use super::quality::QualityPolicy;
use super::queue::Queue;
use super::radio::AutoRadio;
use super::settings::{HiresUpgrade, PlaybackSettings};
use super::state::PlayerState;
use super::suggest::SuggestionRequests;
use super::takeover::Takeover;
use crate::engine::{self, ActiveEngine, Event, Launch};
use crate::integrations::Observers;
use crate::mpv::{MpvIssue, serve::ManifestServer};
use crate::store::Store;
use crate::tidal::TidalClient;
use crate::tidal::models::{PlaybackSession, StreamFormat, Track, TrackId};

pub use super::command::{Cmd, Slot};

/// Load barrier after `Op::Play` (#269): ignores events from the replaced file until the
/// engine reports the new file (`Started` with a matching id, or `Loaded` when no id exists).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Opening {
    #[default]
    Idle,
    Waiting(Option<i64>),
}

pub(super) struct Player {
    pub(super) outlet: Outlet,
    pub(super) tidal: Arc<TidalClient>,
    pub(super) store: Option<Arc<Store>>,
    pub(super) tx: mpsc::Sender<Cmd>,
    pub(super) engine: Result<ActiveEngine, String>,
    /// What it takes to restart the engine after an unexpected stop (gitea#255, `recover.rs`).
    pub(super) launch: Launch,
    pub(super) events_tx: mpsc::Sender<Event>,
    pub(super) last_restart: Option<Instant>,
    pub(super) server: Option<ManifestServer>,
    pub(super) rng: StdRng,
    pub(super) queue: Queue,
    /// Queue from before the last clear or removal, as long as nothing else changed it
    /// (gitea#349).
    pub(super) undo_queue: Option<Queue>,
    pub(super) state: PlayerState,
    /// Last state sent to the UI, and when (`emit.rs`).
    pub(super) emitted: PlayerState,
    pub(super) last_emit: Instant,
    pub(super) changes: tokio::sync::watch::Sender<u64>,
    pub(super) state_changed: bool,
    /// Counters that invalidate resolutions gone stale.
    pub(super) load_req: u64,
    pub(super) preload_req: u64,
    /// Latest seek target while the current track is still resolving or its file still opens
    /// (`holds_seek`).
    pub(super) pending_start: Option<f64>,
    pub(super) resolve_task: Option<tauri::async_runtime::JoinHandle<()>>,
    pub(super) preload_task: Option<tauri::async_runtime::JoinHandle<()>>,
    pub(super) offer_task: Option<tauri::async_runtime::JoinHandle<()>>,
    pub(super) radio_task: Option<tauri::async_runtime::JoinHandle<()>>,
    pub(super) suggestion_task: Option<tauri::async_runtime::JoinHandle<()>>,
    /// The engine has the current track as entry 0 (false after a restore, before playing).
    pub(super) loaded: bool,
    /// An `Op::Play` was sent and the engine has not yet reported the new file (`Started` or
    /// `Loaded`): position and end events still in the channel are the previous file's (#269).
    pub(super) opening: Opening,
    /// Last pause reported while opening, applied once the file is open (`on_opened`).
    pub(super) opening_pause: Option<bool>,
    /// Last thing the engine said of its buffering, which only holds for the track shown once its
    /// file is open (#534).
    pub(super) engine_buffering: bool,
    /// The engine can seek in the file of the last `Op::Play` (`Event::Loaded`): later than the
    /// barrier above, which a file that only starts already lifts (#455).
    pub(super) file_open: bool,
    pub(super) preloading: bool,
    /// Track preloaded as entry 1 of the engine.
    pub(super) next: NextSlot<(Track, StreamFormat, PlaybackSession)>,
    /// Track for which a new URL was already requested after an error.
    pub(super) retried: Option<TrackId>,
    pub(super) failures: u32,
    /// Lost connection: tries again at the same position (#238).
    pub(super) network: NetworkRetry,
    /// Rules for the quality requested from TIDAL (Android settings, gitea#325, gitea#365, gitea#366).
    pub(super) quality: QualityPolicy,
    /// Play another hi-res edition of a track that is not hi-res (gitea#18), or offer it (gitea#59).
    pub(super) hires_upgrade: HiresUpgrade,
    /// Answers to the "Ask" banner per album, for the session: yes = the album's tracks move
    /// to the hi-res edition without asking again, no = nothing more is offered.
    pub(super) hires_answers: HashMap<u64, bool>,
    /// Invalidates offer lookups started for a track that is no longer the current one.
    pub(super) offer_req: u64,
    /// Volume normalization (gitea#82): setting and ReplayGain of the loaded tracks.
    pub(super) normalizer: Normalizer,
    /// Equalizer (gitea#428): setting and applied profile.
    pub(super) equalizer: Equalizer,
    /// Chosen output device, mpv's list and fallback (gitea#79).
    pub(super) output: Output,
    /// Outputs that exclusive mode can open here, and the setting: `state.exclusive` says whether
    /// it applies to the output in use (`exclusive.rs`).
    pub(super) exclusive_support: ExclusiveSupport,
    pub(super) exclusive_wanted: bool,
    /// Pause when the device in use goes away (gitea#348).
    pub(super) pause_on_unplug: bool,
    /// Audio settings kept per output device (gitea#416).
    pub(super) profiles: Profiles,
    /// Deadline of a duration sleep timer (gitea#85, state in `state.sleep`).
    pub(super) sleep_deadline: Option<Instant>,
    /// Automatic radio at the end of the queue (gitea#78).
    pub(super) radio: AutoRadio,
    /// Suggestions mixed into the list (#379).
    pub(super) suggestions: SuggestionRequests,
    pub(super) queue_dirty: bool,
    pub(super) persist_queue: bool,
    pub(super) persist_position: bool,
    pub(super) persist_volume: bool,
    pub(super) persist_profiles: bool,
    pub(super) last_persist: Instant,
    /// Last write started: the next one and a save on close wait for it, so older data does
    /// not overwrite it (gitea#260, #269).
    pub(super) last_write: Option<tokio::task::JoinHandle<()>>,
    /// Last device-profile settings save started: chained for FIFO persistence (#269).
    pub(super) last_profile_save: Option<tokio::task::JoinHandle<()>>,
    /// Time actually listened to the current track, for the local history (gitea#202).
    pub(super) listen: ListenTracker,
    /// Listen of the current stream for TIDAL's play log (#34).
    pub(super) playlog: PlayLogTracker,
    /// Blind test game in progress (gitea#434), with the queue set aside.
    pub(super) blind: Option<BlindTest>,
    /// The game changed: `blind-test` goes out with the next emit.
    pub(super) blind_dirty: bool,
    /// One stream per account (#35).
    pub(super) takeover: Takeover,
    pub(super) observers: Observers,
}

/// What the actor is handed or started before it runs. Everything else in `Player` comes from
/// the settings (`Player::new`): the tests build the same player from their own parts.
pub(super) struct Parts {
    pub(super) outlet: Outlet,
    pub(super) tidal: Arc<TidalClient>,
    pub(super) store: Option<Arc<Store>>,
    pub(super) tx: mpsc::Sender<Cmd>,
    pub(super) engine: Result<ActiveEngine, String>,
    pub(super) mpv_issue: Option<MpvIssue>,
    pub(super) exclusive_support: ExclusiveSupport,
    pub(super) launch: Launch,
    pub(super) events_tx: mpsc::Sender<Event>,
    pub(super) server: Option<ManifestServer>,
    pub(super) output: Output,
    pub(super) takeover: Takeover,
    pub(super) changes: tokio::sync::watch::Sender<u64>,
}

pub fn spawn(
    app: AppHandle,
    tidal: Arc<TidalClient>,
    store: Option<Arc<Store>>,
    launch: Launch,
    // Launched by the user, with no crash just before: resuming is allowed (gitea#353).
    may_resume: bool,
) -> (mpsc::Sender<Cmd>, tokio::sync::watch::Receiver<u64>) {
    let (tx, rx) = mpsc::channel(64);
    let (changes_tx, changes_rx) = tokio::sync::watch::channel(0u64);
    let actor_tx = tx.clone();
    tauri::async_runtime::spawn(async move {
        let (events_tx, events_rx) = mpsc::channel(256);
        let store_startup = store.clone();
        let (settings, stored_profiles, restored_volume, restored_player) =
            tokio::task::spawn_blocking(move || {
                let settings = PlaybackSettings::load(store_startup.as_deref());
                let profiles = profiles::load(store_startup.as_deref());
                let (vol, player) = match store_startup.as_deref() {
                    Some(s) => (s.load_volume(), s.load_player()),
                    None => (Ok(None), Ok(None)),
                };
                (settings, profiles, vol, player)
            })
            .await
            .unwrap_or_else(|_| (PlaybackSettings::default(), Vec::new(), Ok(None), Ok(None)));
        let output = Output::new(settings.audio_device.clone());
        let exclusive_support = ExclusiveSupport::here();
        let exclusive = settings.exclusive
            && (exclusive_support.allows(output.applied())
                || exclusive_support == ExclusiveSupport::UsbDac);
        let mut engine = launch
            .start(
                settings.cache_size,
                output.launch_device(),
                exclusive,
                events_tx.clone(),
            )
            .await;
        let mut mpv_issue = None;
        if let Err(e) = &engine {
            tracing::error!("{e}");
            mpv_issue = engine::diagnose();
            if mpv_issue == Some(MpvIssue::CpuUnsupported) {
                tracing::error!("CPU without AVX2: the bundled mpv cannot run");
                engine = Err(MpvIssue::CpuUnsupported.message().into());
            }
        }
        // Android hands the MPD to Media3 as a `data:` URL: no local server.
        #[cfg(desktop)]
        let server = ManifestServer::start()
            .await
            .inspect_err(|e| tracing::error!("{e}"))
            .ok();
        #[cfg(mobile)]
        let server: Option<ManifestServer> = None;
        let takeover = Takeover::start(Arc::clone(&tidal), actor_tx.clone());
        let parts = Parts {
            outlet: app.into(),
            tidal,
            store,
            tx: actor_tx,
            engine,
            mpv_issue,
            exclusive_support,
            launch,
            events_tx,
            server,
            output,
            takeover,
            changes: changes_tx,
        };
        let rng = StdRng::from_os_rng();
        let mut player = Player::new(parts, &settings, stored_profiles, rng);
        player.apply_restored(restored_volume, restored_player);
        if may_resume && settings.resume_on_launch {
            player.resume_when_signed_in();
        }
        player.apply_loop_file().await;
        player.apply_volume().await;
        player.run(rx, events_rx).await;
    });
    (tx, changes_rx)
}

impl Player {
    /// A player at rest: empty queue, nothing loaded.
    pub(super) fn new(
        parts: Parts,
        settings: &PlaybackSettings,
        stored_profiles: Vec<profiles::Entry>,
        rng: StdRng,
    ) -> Self {
        let equalizer = Equalizer::new(settings.equalizer.clone());
        let exclusive =
            settings.exclusive && parts.exclusive_support.allows(parts.output.applied());
        Self {
            outlet: parts.outlet,
            tidal: parts.tidal,
            store: parts.store,
            tx: parts.tx,
            engine: parts.engine,
            launch: parts.launch,
            events_tx: parts.events_tx,
            last_restart: None,
            server: parts.server,
            rng,
            queue: Queue::default(),
            undo_queue: None,
            state: PlayerState {
                idle: true,
                exclusive,
                mpv_issue: parts.mpv_issue,
                equalizer: equalizer.applied_name(),
                ..PlayerState::default()
            },
            emitted: PlayerState::default(),
            last_emit: Instant::now(),
            changes: parts.changes,
            state_changed: false,
            load_req: 0,
            preload_req: 0,
            pending_start: None,
            resolve_task: None,
            preload_task: None,
            offer_task: None,
            radio_task: None,
            suggestion_task: None,
            loaded: false,
            opening: Opening::Idle,
            opening_pause: None,
            engine_buffering: false,
            file_open: false,
            preloading: false,
            next: NextSlot::default(),
            retried: None,
            failures: 0,
            network: NetworkRetry::default(),
            quality: QualityPolicy::new(settings),
            hires_upgrade: settings.hires_upgrade,
            hires_answers: HashMap::new(),
            offer_req: 0,
            normalizer: Normalizer::new(settings.normalization, exclusive),
            equalizer,
            output: parts.output,
            exclusive_support: parts.exclusive_support,
            exclusive_wanted: settings.exclusive,
            pause_on_unplug: settings.pause_on_unplug,
            profiles: Profiles::new(settings.device_profiles, stored_profiles),
            sleep_deadline: None,
            radio: AutoRadio::new(settings.auto_radio),
            suggestions: SuggestionRequests::new(settings.suggestion_interval),
            queue_dirty: true,
            persist_queue: false,
            persist_position: false,
            persist_volume: false,
            persist_profiles: false,
            last_persist: Instant::now(),
            last_write: None,
            last_profile_save: None,
            listen: ListenTracker::default(),
            playlog: PlayLogTracker::default(),
            blind: None,
            blind_dirty: false,
            takeover: parts.takeover,
            observers: Observers::default(),
        }
    }

    async fn run(mut self, mut cmds: mpsc::Receiver<Cmd>, mut events: mpsc::Receiver<Event>) {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        // Back after a quiet spell: one tick right away, not one per second missed.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let ticking = self.tick_due();
            tokio::select! {
                cmd = cmds.recv() => match cmd {
                    Some(cmd) => self.handle_cmd(cmd).await,
                    None => break,
                },
                Some(ev) = events.recv() => self.handle_event(ev).await,
                _ = tick.tick(), if ticking => {
                    self.persist_if_due();
                    self.check_sleep_timer().await;
                    self.check_blind_deadline().await;
                    self.check_stall().await;
                }
            }
            self.keep_suggesting();
            self.emit();
            self.sync_takeover();
        }
    }

    pub(super) fn is_opening(&self) -> bool {
        !matches!(self.opening, Opening::Idle)
    }

    /// The one-second tick has something to check (#276): a save to write, a sleep timer, a
    /// blind test reveal or a stall to watch. Otherwise the actor sleeps until a command or an
    /// engine event: paused with everything saved, it no longer wakes the phone every second.
    pub(super) fn tick_due(&self) -> bool {
        (self.store.is_some()
            && (self.persist_queue
                || self.persist_position
                || self.persist_volume
                || self.persist_profiles))
            || self.sleep_deadline.is_some()
            || self.blind_reveal_pending()
            || self.stall_watched()
    }

    /// Any change to the queue invalidates the preloaded track (window of 2 entries).
    pub(super) async fn on_queue_changed(&mut self) {
        self.invalidate_next().await;
        self.mark_queue_dirty();
    }

    pub(super) fn mark_queue_dirty(&mut self) {
        self.undo_queue = None;
        self.queue_dirty = true;
        self.persist_queue = true;
        self.pin_queue_tracks();
        // Queue changed: a radio may be asked for again.
        self.radio.asked = None;
    }

    /// Shields the queue's tracks from eviction from the bounded cache (gitea#90): `queue_view`
    /// and the save read them back from it.
    pub(super) fn pin_queue_tracks(&self) {
        let mut ids = self.queue.referenced_ids();
        ids.extend(self.queue.suggestion_reserve());
        if let Some(blind) = &self.blind {
            ids.extend(blind.saved.referenced_ids());
            ids.extend(blind.saved.suggestion_reserve());
        }
        self.tidal.cache.set_pinned(ids);
    }
}
