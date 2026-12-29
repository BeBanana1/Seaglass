//! The player actor from the outside: commands and engine events go in, operations on the
//! engine, events to the UI and claims to TIDAL come out. No app, no mpv, no network: the engine
//! only notes what it is asked (`engine.rs`), the TIDAL client is signed out and the test
//! answers the requests itself.
//!
//! The pure parts (queue, network episodes, next slot…) have their own tests beside them; here
//! are the rules that need the whole actor.

mod blind;
mod dispatch;
mod emit;
pub(crate) mod engine;
mod equalizer;
mod exclusive;
mod network;
mod output;
mod persist;
mod playback;
mod radio;
mod recover;
mod suggest;
mod takeover;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{mpsc, watch};

use super::actor::{Cmd, Parts, Player, Slot};
use super::command::Unresolved;
use super::emit::Outlet;
use super::exclusive::ExclusiveSupport;
use super::output::Output;
use super::settings::PlaybackSettings;
use super::takeover::Takeover;
use crate::engine::{End, Event, Filters, Op};
use crate::integrations::MediaInfo;
use crate::jam::testing::track;
use crate::tidal::TidalClient;
use crate::tidal::models::{
    AudioQuality, PlaybackSession, ReplayGain, Stream, StreamFormat, StreamSource, Track, TrackId,
};
use crate::tidal::pushkin::{Playback, Pushkin};
use engine::{Launch, SilentEngine};

/// Length of every track (`jam::testing::track`), in seconds.
const LENGTH: f64 = 200.0;
/// A position where the next track is preloaded.
const NEAR_END: f64 = 175.0;

/// Events the UI would have received, in order.
#[derive(Clone, Default)]
pub(super) struct Emitted(Arc<Mutex<Vec<(String, Value)>>>);

impl Emitted {
    pub(super) fn push<S: Serialize>(&self, event: &str, payload: S) -> tauri::Result<()> {
        let payload = serde_json::to_value(payload)?;
        self.0.lock().unwrap().push((event.to_owned(), payload));
        Ok(())
    }

    /// Payloads of `event` since the last call for it.
    fn take(&self, event: &str) -> Vec<Value> {
        let mut all = self.0.lock().unwrap();
        let (taken, left) = std::mem::take(&mut *all)
            .into_iter()
            .partition(|(name, _)| name == event);
        *all = left;
        let taken: Vec<(String, Value)> = taken;
        taken.into_iter().map(|(_, payload)| payload).collect()
    }
}

/// The actor and everything around it.
struct Rig {
    player: Player,
    engine: SilentEngine,
    emitted: Emitted,
    cmds: mpsc::Receiver<Cmd>,
    /// Commands the actor's tasks sent, not looked at yet.
    waiting: VecDeque<Cmd>,
    events: mpsc::Receiver<Event>,
    claims: mpsc::UnboundedReceiver<Playback>,
    changes: watch::Receiver<u64>,
}

impl Rig {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(change: impl FnOnce(&mut PlaybackSettings)) -> Self {
        Self::supporting(ExclusiveSupport::AnyDevice, change)
    }

    /// Same, on a system that offers exclusive mode for these outputs.
    fn supporting(
        exclusive_support: ExclusiveSupport,
        change: impl FnOnce(&mut PlaybackSettings),
    ) -> Self {
        let mut settings = PlaybackSettings::default();
        change(&mut settings);
        let (tx, cmds) = mpsc::channel(64);
        let (events_tx, events) = mpsc::channel(256);
        let (changes_tx, changes) = watch::channel(0);
        let (pushkin, claims) = Pushkin::recorded();
        let engine = SilentEngine::default();
        let emitted = Emitted::default();
        let tidal = TidalClient::signed_out();
        let known: Vec<Track> = (1..=60).map(track).collect();
        tidal.cache.insert_all(&known);
        let parts = Parts {
            outlet: Outlet::Recorded(emitted.clone()),
            tidal: Arc::new(tidal),
            store: None,
            tx,
            engine: Ok(engine.clone()),
            mpv_issue: None,
            exclusive_support,
            launch: Launch {
                conf: Default::default(),
                process: Default::default(),
            },
            events_tx,
            server: None,
            output: Output::new(settings.audio_device.clone()),
            takeover: Takeover::new(pushkin),
            changes: changes_tx,
        };
        let player = Player::new(parts, &settings, Vec::new(), StdRng::seed_from_u64(7));
        Self {
            player,
            engine,
            emitted,
            cmds,
            waiting: VecDeque::new(),
            events,
            claims,
            changes,
        }
    }

    // --- In --------------------------------------------------------------------------

    /// A command, then what the actor's loop does after it.
    async fn cmd(&mut self, cmd: Cmd) {
        self.player.handle_cmd(cmd).await;
        self.after().await;
    }

    async fn event(&mut self, event: Event) {
        self.player.handle_event(event).await;
        self.after().await;
    }

    async fn after(&mut self) {
        self.settle();
        // Events the actor sends itself (`invalidate_next`).
        while let Ok(event) = self.events.try_recv() {
            self.player.handle_event(event).await;
            self.settle();
        }
    }

    fn settle(&mut self) {
        self.player.keep_suggesting();
        self.player.emit();
        self.player.sync_takeover();
    }

    async fn at(&mut self, position: f64) {
        self.event(Event::Position(Some(position))).await;
    }

    async fn ended(&mut self) {
        self.at(LENGTH).await;
        self.event(Event::Ended(End::Eof)).await;
    }

    /// The engine opened the file of the last `Op::Play`.
    async fn opened(&mut self) {
        let id = self.engine.play_id();
        self.event(Event::Started(Some(id))).await;
        self.event(Event::Loaded).await;
        self.event(Event::Duration(Some(LENGTH))).await;
        self.event(Event::Paused(false)).await;
    }

    /// Waits for a command from one of the actor's tasks, whatever comes before it.
    async fn sent(&mut self, wanted: impl Fn(&Cmd) -> bool) -> Cmd {
        if let Some(i) = self.waiting.iter().position(&wanted) {
            return self.waiting.remove(i).unwrap();
        }
        loop {
            let cmd = tokio::time::timeout(Duration::from_secs(10), self.cmds.recv())
                .await
                .expect("the actor asked for nothing")
                .unwrap();
            if wanted(&cmd) {
                return cmd;
            }
            self.waiting.push_back(cmd);
        }
    }

    /// Request of the current track that waits for its answer, with where it goes.
    async fn asked_current(&mut self) -> (u64, Slot) {
        assert!(self.player.state.loading, "no track is being loaded");
        let wanted = self.player.load_req;
        let cmd = self
            .sent(|cmd| {
                matches!(cmd, Cmd::Resolved { request, slot: Slot::Current { .. }, .. }
                    if *request == wanted)
            })
            .await;
        match cmd {
            Cmd::Resolved { request, slot, .. } => (request, slot),
            _ => unreachable!(),
        }
    }

    /// Same for the preload, with its track.
    async fn asked_next(&mut self) -> (u64, TrackId) {
        assert!(self.player.preloading, "no track is being preloaded");
        let wanted = self.player.preload_req;
        let cmd = self
            .sent(|cmd| {
                matches!(cmd, Cmd::Resolved { request, slot: Slot::Next(_), .. }
                    if *request == wanted)
            })
            .await;
        match cmd {
            Cmd::Resolved {
                request,
                slot: Slot::Next(id),
                ..
            } => (request, id),
            _ => unreachable!(),
        }
    }

    /// The current track's stream arrives.
    async fn resolve(&mut self) {
        let id = self.player.queue.current().unwrap();
        self.resolve_with(Ok(Box::new((track(id.0), stream(id)))))
            .await;
    }

    async fn resolve_with(&mut self, result: Result<Box<(Track, Stream)>, Unresolved>) {
        let (request, slot) = self.asked_current().await;
        self.cmd(Cmd::Resolved {
            request,
            slot,
            result,
        })
        .await;
    }

    /// The next track's stream arrives; answers the track.
    async fn resolve_next(&mut self) -> u64 {
        let (request, id) = self.asked_next().await;
        self.cmd(Cmd::Resolved {
            request,
            slot: Slot::Next(id),
            result: Ok(Box::new((track(id.0), stream(id)))),
        })
        .await;
        id.0
    }

    async fn pick(&mut self, ids: &[u64], start: usize) {
        self.cmd(Cmd::PlayTracks {
            ids: ids.iter().copied().map(TrackId).collect(),
            start,
            shuffle: None,
            source: None,
        })
        .await;
    }

    /// `ids` from the first one, heard; the operations and events so far are forgotten.
    async fn playing(ids: &[u64]) -> Self {
        Self::new().play(ids).await
    }

    async fn play(mut self, ids: &[u64]) -> Self {
        self.pick(ids, 0).await;
        self.resolve().await;
        self.opened().await;
        self.at(1.0).await;
        self.forget();
        self
    }

    /// Same, with the second track waiting in the engine.
    async fn preloaded(ids: &[u64]) -> Self {
        let mut rig = Self::playing(ids).await;
        rig.at(NEAR_END).await;
        assert_eq!(rig.resolve_next().await, ids[1]);
        assert!(rig.player.next.is_loaded());
        rig.forget();
        rig
    }

    // --- Out -------------------------------------------------------------------------

    fn forget(&mut self) {
        self.ops();
        self.claims();
        self.emitted.0.lock().unwrap().clear();
        self.changes.mark_unchanged();
    }

    fn ops(&self) -> Vec<Op> {
        self.engine.take_ops()
    }

    fn claims(&mut self) -> Vec<Playback> {
        std::iter::from_fn(|| self.claims.try_recv().ok()).collect()
    }

    /// Level of each toast, with the name of a refusal: "error", "error:stopped".
    fn toasts(&self) -> Vec<String> {
        let text = |toast: &Value, key: &str| toast[key].as_str().map(str::to_owned);
        self.emitted
            .take("toast")
            .iter()
            .map(|toast| match text(toast, "kind") {
                Some(kind) => format!("{}:{kind}", text(toast, "level").unwrap()),
                None => text(toast, "level").unwrap(),
            })
            .collect()
    }

    /// Track shown.
    fn shown(&self) -> Option<u64> {
        self.player.state.track.as_ref().map(|t| t.id.0)
    }
}

fn url(id: u64) -> String {
    format!("https://audio.example/{id}")
}

/// Loads `id` as the only entry of the engine.
fn play(id: u64, start: f64) -> Op {
    Op::Play {
        url: url(id),
        start,
        filters: Filters::default(),
    }
}

fn preload(id: u64) -> Op {
    Op::Preload {
        url: url(id),
        filters: Filters::default(),
        media: Some(MediaInfo::of(&track(id))),
    }
}

/// What TIDAL answers for `id`: 16 bits at 44.1 kHz, 6 dB too loud.
fn stream(id: TrackId) -> Stream {
    Stream {
        format: StreamFormat {
            quality: AudioQuality::Lossless,
            codec: "flac".into(),
            bit_depth: Some(16),
            sample_rate: Some(44_100),
            bitrate: None,
            hires_edition: None,
        },
        source: StreamSource::Direct(url(id.0)),
        gain: ReplayGain {
            track_gain: Some(-6.0),
            track_peak: Some(1.0),
            ..ReplayGain::default()
        },
        session: PlaybackSession {
            id: format!("session-{id}"),
            requested: id,
            served: id,
            presentation: "FULL".into(),
            audio_mode: None,
            quality: AudioQuality::Lossless,
        },
    }
}

fn unresolved(network: bool) -> Unresolved {
    Unresolved {
        message: "refused".into(),
        network,
    }
}
