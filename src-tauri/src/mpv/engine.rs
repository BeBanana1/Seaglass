//! mpv engine: translates `engine::Op` operations into JSON IPC commands and mpv's events
//! into `engine::Event`. Pure tested logic, except `MpvEngine::start`.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::{Mutex, mpsc};

use super::chains::Chains;
use super::device::INIT_FAILED;
use super::events::{EndReason, MpvEvent, Property};
use super::filters::{af_value, chain, file_options};
use super::process::ProcessGuard;
use super::{COMMAND_TIMEOUT, CacheSize, MpvError, MpvHandle};
use crate::engine::{End, Engine, Event, Filters, Op};
use crate::i18n::tr;

pub struct MpvEngine(Arc<Link>);

/// mpv, shared by the actor's operations and the task that reads the events.
struct Link {
    handle: MpvHandle,
    process: Arc<ProcessGuard>,
    /// Held until mpv has answered: both sides change the same filters.
    chains: Mutex<Chains>,
}

/// What it takes to start mpv: its dedicated config and the process guard (stopped when
/// the app exits and before an update).
#[cfg_attr(test, allow(dead_code))] // The tests have their own (`engine.rs`).
pub struct Launch {
    pub conf: std::path::PathBuf,
    pub process: Arc<ProcessGuard>,
}

#[cfg_attr(test, allow(dead_code))]
impl Launch {
    pub async fn start(
        &self,
        cache: CacheSize,
        audio_device: Option<&str>,
        exclusive: bool,
        events: mpsc::Sender<Event>,
    ) -> Result<MpvEngine, String> {
        let output = Output {
            device: audio_device,
            exclusive,
        };
        MpvEngine::start(&self.conf, cache, output, &self.process, events).await
    }

    /// False while the app closes or updates: mpv was stopped on purpose.
    pub fn may_restart(&self) -> bool {
        !self.process.closing()
    }
}

/// Output asked for at launch: device (`None` = system default) and
/// exclusive mode (gitea#245).
#[derive(Debug, Clone, Copy, Default)]
pub struct Output<'a> {
    pub device: Option<&'a str>,
    pub exclusive: bool,
}

impl MpvEngine {
    /// Starts mpv (process kept by `process`), connects to it and forwards its translated
    /// events to `events`.
    pub async fn start(
        conf: &std::path::Path,
        cache: CacheSize,
        output: Output<'_>,
        process: &Arc<ProcessGuard>,
        events: mpsc::Sender<Event>,
    ) -> Result<Self, String> {
        let pipe = super::process::new_pipe_name();
        let mpv = super::process::spawn(conf, cache, output.device, output.exclusive, &pipe)
            .map_err(|e| e.to_string())?;
        if !process.set(mpv) {
            return Err(tr(
                "mpv arrêté : fermeture de l'application",
                "mpv stopped: app closing",
            )
            .into());
        }
        let (raw_tx, mut raw_rx) = mpsc::channel(256);
        let handle = match super::ipc::connect(raw_tx, &pipe, || process.has_exited()).await {
            Ok(handle) => handle,
            Err(e) => {
                process.terminate();
                return Err(e.to_string());
            }
        };
        let link = Arc::new(Link::new(handle, Arc::clone(process)));
        let watching = Arc::clone(&link);
        #[cfg(target_os = "macos")]
        let default_device = tokio::spawn(follow_default_device(events.clone()));
        tokio::spawn(async move {
            while let Some(ev) = raw_rx.recv().await {
                watching.follow(&ev).await;
                if let Some(ev) = translate(ev)
                    && events.send(ev).await.is_err()
                {
                    break;
                }
            }
            #[cfg(target_os = "macos")]
            default_device.abort();
        });
        Ok(Self(link))
    }
}

/// Waits for a change, then for `quiet` without another one: counted from the last, not the first.
/// `false` once there is no sender left.
#[cfg(any(target_os = "macos", test))]
async fn settled(changes: &mut tokio::sync::watch::Receiver<()>, quiet: Duration) -> bool {
    if changes.changed().await.is_err() {
        return false;
    }
    loop {
        match tokio::time::timeout(quiet, changes.changed()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return false,
            Err(_) => return true,
        }
    }
}

/// Tells the actor that macOS has another default output (#547). mpv hears of it too, but only
/// sends `audio-device-list` when its value changes, and the same devices are still listed.
#[cfg(target_os = "macos")]
async fn follow_default_device(events: mpsc::Sender<Event>) {
    /// When a device is unplugged, macOS changes the default output at the same time: mpv's new
    /// list has to reach the actor first, which pauses if the device in use is no longer there.
    const SETTLE: Duration = Duration::from_millis(500);

    let mut changes = super::coreaudio::default_output_changes();
    while settled(&mut changes, SETTLE).await {
        if events.send(Event::DefaultDevice).await.is_err() {
            break;
        }
    }
}

impl Link {
    fn new(handle: MpvHandle, process: Arc<ProcessGuard>) -> Self {
        Self {
            handle,
            process,
            chains: Mutex::default(),
        }
    }

    /// Sends a command and waits for its reply. With none within `limit`, mpv is frozen: it is
    /// stopped, and the pipe closing gives `Event::Stopped`, so the actor restarts it
    /// (gitea#255). Without this timeout, the actor would stay stuck on the command and nothing
    /// would answer anymore.
    async fn send(&self, command: Value, limit: Duration) -> super::Result<Value> {
        match tokio::time::timeout(limit, self.handle.command(command)).await {
            Ok(reply) => reply,
            Err(_) => {
                tracing::error!("mpv has not answered for {limit:?}, stopping the process");
                self.process.terminate();
                Err(MpvError::Frozen)
            }
        }
    }

    /// Sends the operation's commands in order, up to the first refused one.
    async fn apply(&self, op: Op, limit: Duration) -> super::Result<Option<i64>> {
        let mut chains = self.chains.lock().await;
        match &op {
            Op::CurrentFilters(filters) | Op::PreviewFilters(filters) => {
                self.set_filters(&mut chains, filters, limit).await?;
                return Ok(None);
            }
            // mpv is about to rebuild its filters: not from the old gains.
            Op::Seek(_) | Op::OutputDevice(_) | Op::Exclusive(_) => {
                self.catch_up(&mut chains, limit).await;
            }
            _ => {}
        }
        let is_play = matches!(op, Op::Play { .. });
        let mut entry_id = None;
        for (i, command) in commands(&op).into_iter().enumerate() {
            let value = self.send(command, limit).await?;
            // The first command is the one that changes the window: noted once mpv took it (#455),
            // whatever becomes of the next one. `Play` refused at `pause` has loaded its file.
            if i == 0 {
                chains.apply(&op);
                if is_play {
                    entry_id = value.get("playlist_entry_id").and_then(Value::as_i64);
                    chains.opening(entry_id);
                }
            }
        }
        Ok(entry_id)
    }

    /// New filters for the file being played: the gains alone when that is all that changes,
    /// without a click (#364), otherwise the whole chain.
    async fn set_filters(
        &self,
        chains: &mut Chains,
        filters: &Filters,
        limit: Duration,
    ) -> super::Result<()> {
        let target = chain(filters);
        // `follow` gives them to the file as soon as it starts.
        if chains.is_opening() {
            chains.heard(target);
            return Ok(());
        }
        if let Some(commands) = chains.commands_to(&target) {
            match self.send_all(commands, limit).await {
                Ok(()) => {
                    chains.heard(target);
                    return Ok(());
                }
                // No running filter: file still loading, or already read to its end.
                Err(MpvError::Command(e)) => tracing::debug!("gains not changed live: {e}"),
                Err(e) => return Err(e),
            }
        }
        self.send(set_af(&af_value(&target)), limit).await?;
        chains.set(target);
        Ok(())
    }

    async fn send_all(&self, commands: Vec<Value>, limit: Duration) -> super::Result<()> {
        for command in commands {
            self.send(command, limit).await?;
        }
        Ok(())
    }

    /// Gives the `af` option the gains changed since (`Chains`).
    async fn catch_up(&self, chains: &mut Chains, limit: Duration) {
        let Some(af) = chains.behind() else {
            return;
        };
        match self.send(set_af(&af), limit).await {
            Ok(_) => chains.caught_up(),
            Err(e) => tracing::warn!("filters not updated: {e}"),
        }
    }

    /// What an event says about the filters, before the actor hears of it.
    async fn follow(&self, ev: &MpvEvent) {
        match ev {
            // Gains changed while the file was being opened: before its first sample.
            MpvEvent::StartFile(entry) => {
                let mut chains = self.chains.lock().await;
                chains.started(*entry);
                self.catch_up(&mut chains, COMMAND_TIMEOUT).await;
            }
            MpvEvent::Property(Property::PlaylistPos(Some(1))) => {
                self.chains.lock().await.advanced();
            }
            MpvEvent::FiltersRebuilt => {
                let mut chains = self.chains.lock().await;
                self.catch_up(&mut chains, COMMAND_TIMEOUT).await;
            }
            _ => {}
        }
    }
}

impl Engine for MpvEngine {
    async fn apply(&self, op: Op) -> Result<Option<i64>, String> {
        self.0
            .apply(op, COMMAND_TIMEOUT)
            .await
            .map_err(|e| e.to_string())
    }
}

fn set(name: &str, value: Value) -> Value {
    json!(["set_property", name, value])
}

/// Chain of the file being played. File-local option: reset at the end of the track, the
/// preloaded one keeps its own.
fn set_af(af: &str) -> Value {
    set("file-local-options/af", json!(af))
}

/// mpv commands of an operation.
pub fn commands(op: &Op) -> Vec<Value> {
    // Named arguments: positionally, mpv 0.38 inserted `index` before `options`, and
    // Ubuntu 24.04's mpv 0.37 refuses `… replace -1 start=…` (gitea#316). Both understand them.
    let load = |url: &str, mode: &str, options: Option<String>| {
        let mut cmd = json!({ "name": "loadfile", "url": url, "flags": mode });
        if let Some(options) = options {
            cmd["options"] = json!(options);
        }
        cmd
    };
    match op {
        Op::Play {
            url,
            start,
            filters,
        } => vec![
            load(url, "replace", file_options(*start, filters)),
            set("pause", json!(false)),
        ],
        Op::Preload { url, filters, .. } => vec![load(url, "append", file_options(0.0, filters))],
        // Everything but the entry being played: with `playlist-remove 1`, a removal just as
        // mpv moves to entry 1 would cut the track it had started (#289).
        Op::RemoveNext => vec![json!(["playlist-clear"])],
        Op::DropPrevious => vec![json!(["playlist-remove", 0])],
        Op::Stop | Op::Interrupt { .. } => vec![json!(["stop"])],
        Op::TogglePause => vec![json!(["cycle", "pause"])],
        Op::SetPaused(paused) => vec![set("pause", json!(paused))],
        Op::Seek(secs) => vec![json!(["seek", secs, "absolute"])],
        Op::LoopCurrent(on) => vec![set("loop-file", json!(if *on { "inf" } else { "no" }))],
        Op::Volume { level, muted } => {
            vec![set("volume", json!(level)), set("mute", json!(muted))]
        }
        Op::CacheSize(size) => size
            .set_property_commands()
            .into_iter()
            .map(Value::from)
            .collect(),
        // `Link::set_filters` only replaces the chain when changing gains is not enough.
        Op::CurrentFilters(filters) | Op::PreviewFilters(filters) => {
            vec![set_af(&af_value(&chain(filters)))]
        }
        Op::OutputDevice(id) => vec![set("audio-device", json!(id))],
        Op::Exclusive(on) => vec![set("audio-exclusive", json!(on))],
    }
}

/// mpv event as the actor sees it; `None` if the actor does not care about it.
pub fn translate(ev: MpvEvent) -> Option<Event> {
    Some(match ev {
        MpvEvent::Property(p) => match p {
            // Window of 2 entries: moving to entry 1 means moving on to the preloaded track.
            Property::PlaylistPos(Some(1)) => Event::Advanced,
            Property::PlaylistPos(_) => return None,
            Property::TimePos(t) => Event::Position(t),
            Property::Duration(d) => Event::Duration(d),
            Property::Pause(p) => Event::Paused(p),
            Property::PausedForCache(b) => Event::Buffering(b),
            Property::AudioParams(a) => Event::Format(a),
            Property::CurrentAo(ao) => Event::Driver(ao.map(super::exclusive::driver)),
            Property::IdleActive(i) => Event::Idle(i),
            Property::AudioDeviceList(list) => Event::Devices(list),
            Property::AudioOutParams(a) => Event::DeviceFormat(a),
            Property::DemuxerCacheTime(t) => Event::Cached(t),
        },
        MpvEvent::FileLoaded => Event::Loaded,
        MpvEvent::EndFile { reason, error } => Event::Ended(match reason {
            EndReason::Eof => End::Eof,
            EndReason::Error if error.as_deref() == Some(INIT_FAILED) => End::OutputFailed,
            EndReason::Error => End::Error(error),
            EndReason::Stop | EndReason::Quit | EndReason::Redirect | EndReason::Unknown => {
                return None;
            }
        }),
        MpvEvent::ExclusiveRefused => Event::ExclusiveRefused,
        MpvEvent::Disconnected => Event::Stopped,
        MpvEvent::StartFile(id) => Event::Started(id),
        MpvEvent::FiltersRebuilt => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(g: Option<f64>) -> Filters {
        Filters { gain: g, eq: None }
    }

    /// A second change restarts the wait (#547): the headphones unplugged just after another
    /// change still let mpv's list come first.
    #[tokio::test]
    async fn changes_settle_after_the_last_one() {
        const QUIET: Duration = Duration::from_millis(500);
        let (tx, mut rx) = tokio::sync::watch::channel(());
        tx.send_replace(());
        let sender = async {
            tokio::time::sleep(QUIET / 5).await;
            tx.send_replace(());
            std::time::Instant::now()
        };
        let waiter = async {
            assert!(settled(&mut rx, QUIET).await);
            std::time::Instant::now()
        };
        let (last, done) = tokio::join!(sender, waiter);
        assert!(done.saturating_duration_since(last) >= QUIET);
        assert!(!rx.has_changed().unwrap(), "both changes are one");

        drop(tx);
        assert!(!settled(&mut rx, QUIET).await);
    }

    #[test]
    fn play_replaces_and_unpauses() {
        let play = Op::Play {
            url: "http://x/a.mpd".into(),
            start: 0.0,
            filters: gain(None),
        };
        assert_eq!(
            commands(&play),
            vec![
                json!({ "name": "loadfile", "url": "http://x/a.mpd", "flags": "replace" }),
                json!(["set_property", "pause", false]),
            ]
        );
        let resumed = Op::Play {
            url: "u".into(),
            start: 42.0,
            filters: gain(Some(-6.5)),
        };
        assert_eq!(
            commands(&resumed)[0],
            json!({
                "name": "loadfile",
                "url": "u",
                "flags": "replace",
                "options": "start=42,af=@vol:volume=volume=-6.50dB"
            })
        );
    }

    #[test]
    fn preload_carries_its_own_gain() {
        let preload = Op::Preload {
            url: "u".into(),
            filters: gain(Some(-3.0)),
            media: None,
        };
        assert_eq!(
            commands(&preload),
            vec![json!({
                "name": "loadfile",
                "url": "u",
                "flags": "append",
                "options": "af=@vol:volume=volume=-3.00dB"
            })]
        );
        let plain = Op::Preload {
            url: "u".into(),
            filters: gain(None),
            media: None,
        };
        assert_eq!(
            commands(&plain),
            vec![json!({ "name": "loadfile", "url": "u", "flags": "append" })]
        );
    }

    #[test]
    fn window_and_transport_commands() {
        assert_eq!(commands(&Op::RemoveNext), vec![json!(["playlist-clear"])]);
        assert_eq!(
            commands(&Op::DropPrevious),
            vec![json!(["playlist-remove", 0])]
        );
        assert_eq!(
            commands(&Op::Seek(12.5)),
            vec![json!(["seek", 12.5, "absolute"])]
        );
        assert_eq!(
            commands(&Op::LoopCurrent(true)),
            vec![json!(["set_property", "loop-file", "inf"])]
        );
        assert_eq!(commands(&Op::LoopCurrent(false))[0][2], json!("no"));
        assert_eq!(
            commands(&Op::Volume {
                level: 60,
                muted: true
            }),
            vec![
                json!(["set_property", "volume", 60]),
                json!(["set_property", "mute", true]),
            ]
        );
        assert_eq!(
            commands(&Op::CurrentFilters(gain(None))),
            vec![json!(["set_property", "file-local-options/af", ""])]
        );
        assert_eq!(commands(&Op::CacheSize(CacheSize::Mib64)).len(), 2);
        assert_eq!(
            commands(&Op::Exclusive(true)),
            vec![json!(["set_property", "audio-exclusive", true])]
        );
    }

    #[test]
    fn events_are_translated() {
        let prop = |p| translate(MpvEvent::Property(p));
        assert_eq!(prop(Property::PlaylistPos(Some(1))), Some(Event::Advanced));
        assert_eq!(prop(Property::PlaylistPos(Some(0))), None);
        assert_eq!(prop(Property::PlaylistPos(None)), None);
        assert_eq!(
            prop(Property::TimePos(Some(3.0))),
            Some(Event::Position(Some(3.0)))
        );
        assert_eq!(
            translate(MpvEvent::StartFile(Some(7))),
            Some(Event::Started(Some(7)))
        );
        assert_eq!(
            translate(MpvEvent::StartFile(None)),
            Some(Event::Started(None))
        );
        assert_eq!(translate(MpvEvent::FileLoaded), Some(Event::Loaded));
        assert_eq!(translate(MpvEvent::Disconnected), Some(Event::Stopped));
        for (ao, driver) in [
            ("wasapi", "wasapi"),
            ("coreaudio", "coreaudio"),
            ("coreaudio_exclusive", "coreaudio"),
        ] {
            assert_eq!(
                prop(Property::CurrentAo(Some(ao.into()))),
                Some(Event::Driver(Some(driver.into())))
            );
        }
        assert_eq!(prop(Property::CurrentAo(None)), Some(Event::Driver(None)));
    }

    #[test]
    fn end_reasons() {
        let end = |reason, error: Option<&str>| {
            translate(MpvEvent::EndFile {
                reason,
                error: error.map(str::to_owned),
            })
        };
        assert_eq!(end(EndReason::Eof, None), Some(Event::Ended(End::Eof)));
        assert_eq!(
            end(EndReason::Error, Some(INIT_FAILED)),
            Some(Event::Ended(End::OutputFailed))
        );
        assert_eq!(
            end(EndReason::Error, Some("loading failed")),
            Some(Event::Ended(End::Error(Some("loading failed".into()))))
        );
        assert_eq!(end(EndReason::Stop, None), None);
        assert_eq!(end(EndReason::Redirect, None), None);
    }

    /// Frozen mpv: the operation fails after the timeout instead of blocking the actor (gitea#255).
    #[tokio::test]
    async fn unresponsive_mpv_times_out() {
        let link = Link::new(MpvHandle::unresponsive(), Arc::new(ProcessGuard::default()));
        let start = std::time::Instant::now();
        let result = link
            .apply(Op::SetPaused(true), Duration::from_millis(50))
            .await;
        assert!(matches!(result, Err(MpvError::Frozen)));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    /// An operation mpv refuses leaves the filters as they were; one it only half takes counts
    /// (#455).
    #[tokio::test]
    async fn filters_follow_what_mpv_accepted() {
        let play = |gain| Op::Play {
            url: "a".into(),
            start: 0.0,
            filters: Filters {
                gain: Some(gain),
                eq: None,
            },
        };
        let heard = |gain| {
            chain(&Filters {
                gain: Some(gain),
                eq: None,
            })
        };
        let limit = Duration::from_secs(5);
        // Accepts `loadfile` and `set pause`, refuses the next `loadfile`, then accepts one but
        // refuses its `set pause`.
        let answers = [true, true, false, true, false];
        let handle = MpvHandle::answering(answers);
        let link = Link::new(handle, Arc::new(ProcessGuard::default()));
        link.apply(play(-3.0), limit).await.unwrap();
        link.follow(&MpvEvent::StartFile(None)).await;
        assert!(link.apply(play(-6.0), limit).await.is_err());
        {
            let chains = link.chains.lock().await;
            assert!(!chains.is_opening());
            assert_eq!(chains.commands_to(&heard(-3.0)), Some(vec![]));
        }
        assert!(link.apply(play(-9.0), limit).await.is_err());
        let chains = link.chains.lock().await;
        assert!(chains.is_opening());
        assert_eq!(chains.commands_to(&heard(-9.0)), Some(vec![]));
    }

    /// Real mpv stopped by `terminate` (timed out): the actor receives `Event::Stopped`,
    /// which triggers the restart, and the guard does not think the app is closing (gitea#255).
    /// `cargo test live_engine_terminate -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv"]
    async fn live_engine_terminate() {
        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("mpv/seaglass.conf");
        let guard = Arc::new(ProcessGuard::default());
        let (tx, mut events) = mpsc::channel(256);
        let engine = MpvEngine::start(&conf, CacheSize::Mib32, Output::default(), &guard, tx)
            .await
            .unwrap();
        engine.apply(Op::SetPaused(true)).await.unwrap();
        guard.terminate();
        let stopped = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(ev) = events.recv().await {
                if ev == Event::Stopped {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        assert!(stopped, "Event::Stopped expected");
        assert!(!guard.closing());
        assert!(engine.apply(Op::SetPaused(false)).await.is_err());
        guard.kill();
        assert!(guard.closing());
    }

    /// Real mpv, two short files at low volume: `Play`, `Preload`, moving on (`Advanced`),
    /// `DropPrevious`, then the natural end (`Ended(Eof)`), all seen through the event
    /// translation.
    /// `cargo test live_engine_window -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv on the audio output"]
    async fn live_engine_window() {
        use std::time::Duration;

        use crate::player::normalize::tests::quiet_wav;

        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("mpv/seaglass.conf");
        let guard = Arc::new(ProcessGuard::default());
        let (tx, mut events) = mpsc::channel(256);
        let engine = MpvEngine::start(&conf, CacheSize::Mib32, Output::default(), &guard, tx)
            .await
            .unwrap();
        async fn wait_for(
            events: &mut mpsc::Receiver<Event>,
            pred: fn(&Event) -> bool,
            what: &str,
        ) -> Event {
            tokio::time::timeout(Duration::from_secs(8), async {
                while let Some(ev) = events.recv().await {
                    if pred(&ev) {
                        return ev;
                    }
                }
                panic!("channel closed before: {what}");
            })
            .await
            .unwrap_or_else(|_| panic!("timed out: {what}"))
        }
        let a = quiet_wav("engine-a", 2, 440.0);
        let b = quiet_wav("engine-b", 2, 660.0);
        let url = |p: &std::path::PathBuf| p.to_string_lossy().into_owned();

        engine
            .apply(Op::Volume {
                level: 30,
                muted: false,
            })
            .await
            .unwrap();
        engine
            .apply(Op::Play {
                url: url(&a),
                start: 0.0,
                filters: Filters {
                    gain: Some(-6.0),
                    eq: None,
                },
            })
            .await
            .unwrap();
        wait_for(&mut events, |e| *e == Event::Loaded, "track A loaded").await;
        engine
            .apply(Op::Preload {
                url: url(&b),
                filters: Filters::default(),
                media: None,
            })
            .await
            .unwrap();
        wait_for(&mut events, |e| *e == Event::Advanced, "moved on to B").await;
        engine.apply(Op::DropPrevious).await.unwrap();
        let format = wait_for(
            &mut events,
            |e| matches!(e, Event::Format(Some(_))),
            "format de B",
        )
        .await;
        println!("B: {format:?}");
        wait_for(&mut events, |e| *e == Event::Ended(End::Eof), "end of B").await;
        println!("window: Play → Preload → Advanced → DropPrevious → Ended(Eof)");

        guard.kill();
        for p in [a, b] {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Gains changed while a track plays (#364): its `af` option only gets them when mpv
    /// rebuilds its filters, on a seek, a loop and an output opened again.
    /// `cargo test live_gains_catch_up -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv on the audio output"]
    async fn live_gains_catch_up() {
        use crate::mpv::filters::tests::hd600;
        use crate::player::normalize::tests::quiet_wav;

        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("mpv/seaglass.conf");
        let guard = Arc::new(ProcessGuard::default());
        let (tx, mut events) = mpsc::channel(256);
        let engine = MpvEngine::start(&conf, CacheSize::Mib32, Output::default(), &guard, tx)
            .await
            .unwrap();
        tokio::spawn(async move { while events.recv().await.is_some() {} });
        let file = quiet_wav("live-gains", 3, 440.0);
        let filters = |gain: f64| {
            let mut profile = (*hd600()).clone();
            profile.filters[0].gain = gain;
            Filters {
                gain: None,
                eq: Some(Arc::new(profile)),
            }
        };
        let pause = |ms| tokio::time::sleep(Duration::from_millis(ms));
        // Gain of the first band in the option.
        let option = async || {
            let af = engine.0.handle.command(json!(["get_property", "af"])).await;
            let af = af.unwrap();
            let bass = af.as_array().unwrap().iter().find(|f| f["name"] == "bass");
            bass.unwrap()["params"]["g"].as_str().unwrap().to_owned()
        };
        for op in [
            Op::Volume {
                level: 30,
                muted: false,
            },
            Op::Play {
                url: file.to_string_lossy().into_owned(),
                start: 0.0,
                filters: filters(0.0),
            },
        ] {
            engine.apply(op).await.unwrap();
        }
        pause(500).await;
        for gain in [1.0, 2.0] {
            engine
                .apply(Op::PreviewFilters(filters(gain)))
                .await
                .unwrap();
        }
        engine
            .apply(Op::CurrentFilters(filters(2.0)))
            .await
            .unwrap();
        assert_eq!(option().await, "0.00", "changed live: the option is behind");
        engine.apply(Op::Seek(2.0)).await.unwrap();
        assert_eq!(option().await, "2.00", "before the seek");

        engine.apply(Op::LoopCurrent(true)).await.unwrap();
        pause(300).await;
        engine
            .apply(Op::PreviewFilters(filters(3.0)))
            .await
            .unwrap();
        assert_eq!(option().await, "2.00");
        pause(1500).await;
        assert_eq!(option().await, "3.00", "after the loop");

        engine
            .apply(Op::PreviewFilters(filters(4.0)))
            .await
            .unwrap();
        assert_eq!(option().await, "3.00");
        // As when Windows changes the default device.
        let reload = engine.0.handle.command(json!(["ao-reload"])).await;
        reload.unwrap();
        pause(500).await;
        assert_eq!(option().await, "4.00", "after the output was opened again");

        // Right after `Play`, before mpv has opened the file: for that file, not the one before.
        for gain in [5.0, 6.0, 7.0] {
            let url = file.to_string_lossy().into_owned();
            engine
                .apply(Op::Play {
                    url,
                    start: 0.0,
                    filters: filters(0.0),
                })
                .await
                .unwrap();
            engine
                .apply(Op::PreviewFilters(filters(gain)))
                .await
                .unwrap();
            pause(400).await;
            assert_eq!(option().await, format!("{gain:.2}"), "file being opened");
        }

        guard.kill();
        let _ = std::fs::remove_file(file);
    }

    /// Removing the preloaded track just after mpv moved to it leaves it playing (#289):
    /// `cargo test live_remove_next_at_the_transition -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv on the audio output"]
    async fn live_remove_next_at_the_transition() {
        use std::time::Duration;

        use crate::player::normalize::tests::quiet_wav;

        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("mpv/seaglass.conf");
        let guard = Arc::new(ProcessGuard::default());
        let (tx, mut events) = mpsc::channel(256);
        let engine = MpvEngine::start(&conf, CacheSize::Mib32, Output::default(), &guard, tx)
            .await
            .unwrap();
        let files = [
            quiet_wav("remove-next-a", 1, 440.0),
            quiet_wav("remove-next-b", 2, 660.0),
        ];
        let url = |i: usize| files[i].to_string_lossy().into_owned();
        let filters = Filters::default();
        for op in [
            Op::Volume {
                level: 30,
                muted: false,
            },
            Op::Play {
                url: url(0),
                start: 0.0,
                filters: filters.clone(),
            },
            Op::Preload {
                url: url(1),
                filters,
                media: None,
            },
        ] {
            engine.apply(op).await.unwrap();
        }
        let mut last = 0.0;
        let ended = tokio::time::timeout(Duration::from_secs(8), async {
            let mut advanced = false;
            while let Some(ev) = events.recv().await {
                match ev {
                    Event::Advanced => {
                        advanced = true;
                        engine.apply(Op::RemoveNext).await.unwrap();
                    }
                    Event::Position(Some(t)) if advanced => last = t,
                    Event::Ended(End::Eof) if advanced && last > 0.0 => return true,
                    Event::Idle(true) if advanced => return false,
                    _ => {}
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        guard.kill();
        for p in files {
            let _ = std::fs::remove_file(p);
        }
        println!("track B heard up to {last:.1} s, natural end: {ended}");
        assert!(ended && last > 1.0);
    }
}
