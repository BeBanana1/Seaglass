//! MPRIS server on the session bus (`zbus` 5, already compiled on Linux by the `opener` and
//! `single-instance` plugins). The actor notifies `NowPlaying` through a `watch`; a task updates
//! the `Player` interface and only emits `PropertiesChanged` for what changes.

use std::collections::HashMap;
use std::time::Instant;

use tauri::AppHandle;
use tokio::sync::{mpsc, watch};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};
use zbus::{connection, fdo, interface};

use super::logic::{self, Jump, State};
use crate::integrations::NowPlaying;
use crate::integrations::tray;
use crate::player::Cmd;

const BUS_NAME: &str = "org.mpris.MediaPlayer2.seaglass";
const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

pub struct MprisHandle {
    tx: watch::Sender<Option<NowPlaying>>,
}

impl MprisHandle {
    pub fn update(&self, state: NowPlaying) {
        self.tx.send_replace(Some(state));
    }
}

/// Starts the server in the background; a missing session bus is only logged.
pub fn start(app: AppHandle, player: mpsc::Sender<Cmd>) -> MprisHandle {
    let (tx, rx) = watch::channel(None);
    tauri::async_runtime::spawn(async move {
        if let Err(e) = run(app, player, rx).await {
            tracing::warn!("MPRIS unavailable: {e}");
        }
    });
    MprisHandle { tx }
}

async fn run(
    app: AppHandle,
    player: mpsc::Sender<Cmd>,
    mut rx: watch::Receiver<Option<NowPlaying>>,
) -> zbus::Result<()> {
    let conn = connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, Root { app })?
        .serve_at(
            OBJECT_PATH,
            Player {
                player,
                state: State::default(),
            },
        )?
        .build()
        .await?;
    tracing::info!("MPRIS: {BUS_NAME} published");
    let iface = conn
        .object_server()
        .interface::<_, Player>(OBJECT_PATH)
        .await?;
    while rx.changed().await.is_ok() {
        let Some(np) = rx.borrow_and_update().clone() else {
            continue;
        };
        let emitter = iface.signal_emitter();
        let mut player = iface.get_mut().await;
        let changes = player.state.update(np, Instant::now());
        if let Err(e) = player.emit(&changes, emitter).await {
            tracing::warn!("MPRIS: {e}");
        }
    }
    Ok(())
}

/// `org.mpris.MediaPlayer2`: the app's identity and showing the window again.
struct Root {
    app: AppHandle,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        tray::show_main(&self.app);
    }

    /// `CanQuit` is false: quitting stays a gesture made in the app or the notification area.
    fn quit(&self) {}

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn identity(&self) -> &str {
        "Seaglass"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// `org.mpris.MediaPlayer2.Player`: playback state and commands to the actor.
struct Player {
    player: mpsc::Sender<Cmd>,
    state: State,
}

impl Player {
    async fn jump(&self, jump: Option<Jump>) {
        match jump {
            Some(Jump::To(position)) => self.send(Cmd::Seek(position)).await,
            Some(Jump::Next) => self.send(Cmd::Next).await,
            None => {}
        }
    }

    async fn send(&self, cmd: Cmd) {
        // Logged, nothing to answer: a method of the specification has no error for this.
        let _ = self.hand_over(cmd);
    }

    /// For a property: refused, the client gets an error and nothing is signaled.
    fn hand_over(&self, cmd: Cmd) -> fdo::Result<()> {
        self.player.try_send(cmd).map_err(|_| {
            tracing::warn!("MPRIS: player unavailable or busy");
            fdo::Error::Failed("player unavailable or busy".into())
        })
    }

    async fn emit(&self, c: &logic::Changes, e: &SignalEmitter<'_>) -> zbus::Result<()> {
        if c.metadata {
            self.metadata_changed(e).await?;
        }
        if c.status {
            self.playback_status_changed(e).await?;
        }
        if c.loop_status {
            self.loop_status_changed(e).await?;
        }
        if c.shuffle {
            self.shuffle_changed(e).await?;
        }
        if c.volume {
            self.volume_changed(e).await?;
        }
        if c.controls {
            self.can_go_next_changed(e).await?;
            self.can_go_previous_changed(e).await?;
            self.can_play_changed(e).await?;
            self.can_pause_changed(e).await?;
            self.can_seek_changed(e).await?;
        }
        if let Some(position) = c.seeked {
            Self::seeked(e, logic::micros(position)).await?;
        }
        Ok(())
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    async fn next(&self) {
        self.send(Cmd::Next).await;
    }

    async fn previous(&self) {
        self.send(Cmd::Previous).await;
    }

    async fn pause(&self) {
        self.send(Cmd::SetPaused(true)).await;
    }

    async fn play_pause(&self) {
        self.send(Cmd::TogglePause).await;
    }

    /// The player has no stop: pausing stands in for it.
    async fn stop(&self) {
        self.send(Cmd::SetPaused(true)).await;
    }

    async fn play(&self) {
        self.send(Cmd::SetPaused(false)).await;
    }

    async fn seek(&self, offset: i64) {
        self.jump(self.state.seek(offset, Instant::now())).await;
    }

    async fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        self.jump(self.state.set_position(track_id.as_str(), position))
            .await;
    }

    fn open_uri(&self, _uri: &str) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("OpenUri".into()))
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        self.state.status()
    }

    #[zbus(property)]
    fn loop_status(&self) -> &str {
        self.state
            .now_playing()
            .map_or("None", |np| logic::loop_status(np.repeat))
    }

    #[zbus(property)]
    async fn set_loop_status(&mut self, value: String) -> fdo::Result<()> {
        let repeat = logic::parse_loop_status(&value)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown LoopStatus: {value}")))?;
        self.hand_over(Cmd::SetRepeat(repeat))?;
        self.state.expect(|np| np.repeat = repeat);
        Ok(())
    }

    /// `const`: it never changes, and setting it must not signal it.
    #[zbus(property(emits_changed_signal = "const"))]
    fn rate(&self) -> f64 {
        1.0
    }

    /// A single rate: the specification asks to ignore any other value.
    #[zbus(property)]
    fn set_rate(&mut self, _rate: f64) {}

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.state.now_playing().is_some_and(|np| np.shuffle)
    }

    #[zbus(property)]
    async fn set_shuffle(&mut self, value: bool) -> fdo::Result<()> {
        self.hand_over(Cmd::SetShuffle(value))?;
        self.state.expect(|np| np.shuffle = value);
        Ok(())
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut map = HashMap::new();
        let Some(meta) = self.state.metadata() else {
            if let Ok(path) = ObjectPath::try_from(logic::NO_TRACK) {
                insert(&mut map, "mpris:trackid", path);
            }
            return map;
        };
        if let Ok(path) = ObjectPath::try_from(meta.track_id) {
            insert(&mut map, "mpris:trackid", path);
        }
        insert(&mut map, "mpris:length", meta.length);
        insert(&mut map, "xesam:title", meta.title);
        insert(&mut map, "xesam:artist", meta.artists);
        insert(&mut map, "xesam:album", meta.album);
        if let Some(url) = meta.art_url {
            insert(&mut map, "mpris:artUrl", url);
        }
        map
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.state.now_playing().map_or(1.0, |np| np.volume)
    }

    #[zbus(property)]
    async fn set_volume(&mut self, value: f64) -> fdo::Result<()> {
        let level = logic::volume_level(value);
        self.hand_over(Cmd::SetVolume(level))?;
        // As the player will give it (`NowPlaying::from_player`).
        self.state.expect(|np| np.volume = f64::from(level) / 100.0);
        Ok(())
    }

    /// Read on demand and never signaled (specification): `Seeked` covers the jumps.
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        logic::micros(self.state.position(Instant::now()))
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.state.can_go_next()
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.state.can_go_previous()
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.state.can_play()
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.state.can_play()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.state.can_seek()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

fn insert<'a>(map: &mut HashMap<String, OwnedValue>, key: &str, value: impl Into<Value<'a>>) {
    if let Ok(value) = OwnedValue::try_from(value.into()) {
        map.insert(key.to_owned(), value);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::StreamExt;
    use zbus::fdo::PropertiesProxy;
    use zbus::names::InterfaceName;

    use super::*;
    use crate::integrations::PlaybackStatus;
    use crate::player::Repeat;

    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

    /// Needs a session bus: `dbus-run-session -- cargo test live_mpris -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_mpris_setters_signal_the_new_value_once() {
        let (player, mut commands) = mpsc::channel(1);
        let mut state = State::default();
        let np = NowPlaying {
            media: None,
            status: PlaybackStatus::Stopped,
            position: 0.0,
            has_next: false,
            has_previous: false,
            shuffle: false,
            repeat: Repeat::Off,
            volume: 1.0,
        };
        state.update(np, Instant::now());
        let server = connection::Builder::session()
            .unwrap()
            .serve_at(OBJECT_PATH, Player { player, state })
            .unwrap()
            .build()
            .await
            .unwrap();
        let client = zbus::Connection::session().await.unwrap();
        let name = server.unique_name().unwrap().clone();
        let properties = PropertiesProxy::new(&client, name, OBJECT_PATH)
            .await
            .unwrap();
        let mut signals = properties.receive_properties_changed().await.unwrap();
        let iface = InterfaceName::try_from(PLAYER).unwrap();
        let set =
            async |name: &str, value: Value<'_>| properties.set(iface.clone(), name, value).await;

        // Without a signal, the next one received is the volume's.
        set("Rate", 2.0.into()).await.unwrap();
        set("Volume", 0.5.into()).await.unwrap();
        let signal = tokio::time::timeout(Duration::from_secs(3), signals.next());
        let signal = signal.await.unwrap().unwrap();
        let changed = signal.args().unwrap().changed_properties;
        assert_eq!(changed.keys().collect::<Vec<_>>(), [&"Volume"]);
        assert_eq!(f64::try_from(&changed["Volume"]).unwrap(), 0.5);

        // The command of the volume still fills the channel: refused, and nothing is signaled.
        assert!(set("Shuffle", true.into()).await.is_err());
        let silence = tokio::time::timeout(Duration::from_millis(300), signals.next());
        assert!(silence.await.is_err(), "signaled without a change");
        assert!(matches!(commands.try_recv(), Ok(Cmd::SetVolume(50))));
    }
}
