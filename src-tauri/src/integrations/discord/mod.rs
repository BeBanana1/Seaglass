//! Discord presence (gitea#215, desktop only): "Listening to Seaglass" with the current track.
//!
//! Off by default (`UiSettings::discord` setting). When the setting is on, a task connects to every
//! Discord client on the computer and looks for new ones every 15 s. Each only gets the activity
//! when it changes (track, playback, jump).

mod activity;
#[cfg(test)]
mod fake;
mod ipc;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::Instant;

use super::NowPlaying;
use activity::Activity;

/// Delay between two looks for the Discord clients not connected yet, or that closed.
const RETRY: Duration = Duration::from_secs(15);
/// Discord accepts 5 updates per 20 s; beyond that, the last one waits its turn.
const MIN_INTERVAL: Duration = Duration::from_secs(4);

static ENABLED: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::Sender::new(false));

/// The user's setting, applied at startup and on every `set_ui_settings`.
pub fn set_enabled(on: bool) {
    ENABLED.send_if_modified(|v| {
        let changed = *v != on;
        *v = on;
        changed
    });
}

/// Discord application identifier: the `DISCORD_CLIENT_ID` variable at launch, otherwise the one
/// from `.env` compiled in by `build.rs`. Missing: the setting is not offered.
pub fn client_id() -> Option<String> {
    std::env::var("DISCORD_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("SEAGLASS_DISCORD_CLIENT_ID").map(str::to_owned))
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
}

pub struct DiscordHandle {
    tx: watch::Sender<Option<NowPlaying>>,
}

impl DiscordHandle {
    pub fn update(&self, state: NowPlaying) {
        self.tx.send_replace(Some(state));
    }
}

pub fn start(client_id: String) -> DiscordHandle {
    let (tx, rx) = watch::channel(None);
    tauri::async_runtime::spawn(run(client_id, rx, ENABLED.subscribe(), ipc::addresses));
    DiscordHandle { tx }
}

async fn run(
    client_id: String,
    playing: watch::Receiver<Option<NowPlaying>>,
    mut enabled: watch::Receiver<bool>,
    addresses: impl Fn() -> Vec<PathBuf> + Sync,
) {
    loop {
        if enabled.wait_for(|on| *on).await.is_err() {
            return;
        }
        // Turned off, the connections go with `every_client`: each Discord clears the presence.
        tokio::select! {
            () = every_client(&client_id, &playing, &addresses, RETRY) => return,
            r = enabled.wait_for(|on| !*on) => if r.is_err() { return; },
        }
    }
}

/// Keeps every Discord client up to date, until the player is gone. Stopping at the first one that
/// answers left the presence to chance: with another client or a tool that also opens a Discord
/// pipe, the one the user looks at could get nothing, and it changed with the order they started
/// in (#493). Each has its own task, so that a silent one does not hold up the others.
async fn every_client(
    client_id: &str,
    playing: &watch::Receiver<Option<NowPlaying>>,
    addresses: &(impl Fn() -> Vec<PathBuf> + Sync),
    retry: Duration,
) {
    let mut tasks = JoinSet::new();
    let mut clients: HashMap<PathBuf, AbortHandle> = HashMap::new();
    while playing.has_changed().is_ok() {
        while tasks.try_join_next().is_some() {}
        clients.retain(|_, task| !task.is_finished());
        for address in addresses() {
            clients.entry(address).or_insert_with_key(|address| {
                tasks.spawn(client(
                    address.clone(),
                    client_id.to_owned(),
                    playing.clone(),
                ))
            });
        }
        tokio::time::sleep(retry).await;
    }
}

/// One Discord client, from the connection to its end.
async fn client(
    address: PathBuf,
    client_id: String,
    mut playing: watch::Receiver<Option<NowPlaying>>,
) {
    let name = pipe_name(&address);
    let mut conn = match ipc::open(&address, &client_id).await {
        Ok(conn) => conn,
        // No client there, the usual case of most addresses.
        Err(ipc::IpcError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            tracing::debug!("{name}: {e}");
            return;
        }
    };
    tracing::info!("Discord connected ({name})");
    if let Err(e) = session(&mut conn, &mut playing, MIN_INTERVAL).await {
        tracing::info!("Discord ({name}): {e}");
    }
}

/// `discord-ipc-<n>`, for the log: which clients got the presence, without the user's folders.
fn pipe_name(address: &Path) -> String {
    address
        .file_name()
        .unwrap_or(address.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Sends the activity each time it changes, at most once per `interval`. `Ok`: the player is gone.
async fn session<S>(
    conn: &mut ipc::Connection<S>,
    playing: &mut watch::Receiver<Option<NowPlaying>>,
    interval: Duration,
) -> Result<(), ipc::IpcError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + 'static,
{
    let mut sent: Option<Activity> = None;
    let mut last_send: Option<Instant> = None;
    let mut wake: Option<Instant> = None;
    let mut dirty = true;
    loop {
        if dirty {
            dirty = false;
            // Set again below if an update still waits its turn. A pause taken back meanwhile
            // leaves nothing to send: kept, a due time would wake the loop without end (#405).
            wake = None;
            let next = activity::desired(
                playing.borrow_and_update().as_ref(),
                sent.as_ref(),
                now_ms(),
            );
            if activity::needs_update(sent.as_ref(), next.as_ref()) {
                let ready_at = last_send.map(|t| t + interval);
                if ready_at.is_none_or(|t| t <= Instant::now()) {
                    conn.set_activity(next.as_ref().map(Activity::to_json))
                        .await?;
                    sent = next;
                    last_send = Some(Instant::now());
                } else {
                    wake = ready_at;
                }
            }
        }
        tokio::select! {
            r = playing.changed() => {
                if r.is_err() {
                    return Ok(());
                }
                dirty = true;
            }
            frame = conn.recv() => conn.handle(frame.ok_or(ipc::IpcError::Closed)?).await?,
            _ = tokio::time::sleep_until(wake.unwrap_or_else(Instant::now)), if wake.is_some() => {
                dirty = true;
            }
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use std::pin::{Pin, pin};

    use super::*;
    use crate::integrations::{MediaInfo, PlaybackStatus};
    use crate::player::Repeat;

    fn playing(status: PlaybackStatus) -> NowPlaying {
        NowPlaying {
            media: Some(MediaInfo {
                track_id: 1_632_061,
                title: "Billie Jean".into(),
                artist: "Michael Jackson".into(),
                album: "Thriller 25 Super Deluxe Edition".into(),
                // Cover checked in the app (URL from the queue): here only the protocol.
                cover_url: None,
                duration: 294.0,
            }),
            status,
            position: 30.0,
            has_next: false,
            has_previous: false,
            shuffle: false,
            repeat: Repeat::Off,
            volume: 1.0,
        }
    }

    /// Lets `session` run for `time`; answers how many times it had something to do.
    async fn turns<T>(mut session: Pin<&mut impl Future<Output = T>>, time: Duration) -> usize {
        let mut turns = 0;
        let counted = std::future::poll_fn(|cx| {
            turns += 1;
            session.as_mut().poll(cx)
        });
        let running = tokio::time::timeout(time, counted).await.is_err();
        assert!(running, "the session ended");
        turns
    }

    /// In real time: tokio's paused clock is a feature that would build tokio, and all that depends
    /// on it, a second time for the tests.
    #[tokio::test]
    async fn a_pause_taken_back_before_it_is_sent_leaves_nothing_to_do() {
        const INTERVAL: Duration = Duration::from_millis(200);
        let (mut conn, _discord) = ipc::connected().await;
        let (tx, mut state) = watch::channel(Some(playing(PlaybackStatus::Playing)));
        let mut session = pin!(session(&mut conn, &mut state, INTERVAL));
        let start = Instant::now();
        turns(session.as_mut(), Duration::ZERO).await;
        for status in [PlaybackStatus::Paused, PlaybackStatus::Playing] {
            tx.send_replace(Some(playing(status)));
            turns(session.as_mut(), Duration::ZERO).await;
        }
        // Later, the pause would have been sent and the test would check nothing.
        assert!(start.elapsed() < INTERVAL, "machine too slow for this test");
        // Past the time the pause would have been sent at: hundreds of turns before #405.
        let turns = turns(session.as_mut(), INTERVAL * 3 / 2).await;
        assert!(turns < 20, "{turns} turns with nothing to send");
    }

    /// Enough for an answer, and less than the 5 s a silent client is given.
    const SOON: Duration = Duration::from_secs(3);

    async fn soon<T>(what: impl Future<Output = T>) -> T {
        tokio::time::timeout(SOON, what).await.expect("too long")
    }

    #[tokio::test]
    async fn every_client_that_answers_gets_the_activity() {
        let addresses = ["silent", "one", "two"].map(|n| fake::address(&format!("all-{n}")));
        let _silent = fake::Listener::new(&addresses[0]);
        let one = fake::Listener::new(&addresses[1]);
        let two = fake::Listener::new(&addresses[2]);
        let (_tx, state) = watch::channel(Some(playing(PlaybackStatus::Playing)));
        let addresses = || addresses.to_vec();
        let received = async {
            let (mut one, mut two) = tokio::join!(one.discord(), two.discord());
            assert_eq!(one.activity().await["details"], "Billie Jean");
            assert_eq!(two.activity().await["details"], "Billie Jean");
        };
        tokio::select! {
            () = every_client("1", &state, &addresses, RETRY) => panic!("the player is still there"),
            () = soon(received) => {}
        }
    }

    #[tokio::test]
    async fn a_client_is_found_whenever_it_starts() {
        const LOOK: Duration = Duration::from_millis(50);
        let [early, late] = ["early", "late"].map(|n| fake::address(&format!("start-{n}")));
        let listener = fake::Listener::new(&early);
        let (_tx, state) = watch::channel(Some(playing(PlaybackStatus::Playing)));
        let addresses = || vec![early.clone(), late.clone()];
        let received = async {
            let mut first = listener.discord().await;
            assert_eq!(first.activity().await["details"], "Billie Jean");
            // Another one starts while the first is connected.
            let mut second = fake::Listener::new(&late).discord().await;
            assert_eq!(second.activity().await["details"], "Billie Jean");
            // The first restarts.
            drop(first);
            let mut first = fake::Listener::new(&early).discord().await;
            assert_eq!(first.activity().await["details"], "Billie Jean");
        };
        tokio::select! {
            () = every_client("1", &state, &addresses, LOOK) => panic!("the player is still there"),
            () = soon(received) => {}
        }
    }

    #[tokio::test]
    async fn turned_off_every_connection_closes() {
        let addresses = ["one", "two"].map(|n| fake::address(&format!("off-{n}")));
        let one = fake::Listener::new(&addresses[0]);
        let two = fake::Listener::new(&addresses[1]);
        let (_tx, state) = watch::channel(Some(playing(PlaybackStatus::Playing)));
        let (on, enabled) = watch::channel(true);
        let closed = async {
            let (mut one, mut two) = tokio::join!(one.discord(), two.discord());
            on.send_replace(false);
            tokio::join!(one.closed(), two.closed());
        };
        tokio::select! {
            () = run("1".into(), state, enabled, || addresses.to_vec()) => panic!("still running"),
            () = soon(closed) => {}
        }
    }

    /// Against the real Discord (every client running on the computer, `DISCORD_CLIENT_ID` in
    /// `.env`): `cargo test live_discord -- --ignored --nocapture`, then look at the profile.
    #[tokio::test]
    #[ignore]
    async fn live_discord() {
        let id = client_id().expect("DISCORD_CLIENT_ID missing from .env");
        let np = playing(PlaybackStatus::Playing);
        let activity = activity::desired(Some(&np), None, now_ms()).unwrap();
        let mut clients = Vec::new();
        for address in ipc::addresses() {
            let Ok(mut conn) = ipc::open(&address, &id).await else {
                continue;
            };
            conn.set_activity(Some(activity.to_json())).await.unwrap();
            let reply = tokio::time::timeout(Duration::from_secs(5), conn.recv())
                .await
                .expect("no reply")
                .expect("connection closed");
            println!("{}: {}", address.display(), reply.payload);
            assert_eq!(reply.payload["cmd"], "SET_ACTIVITY");
            assert_ne!(reply.payload["evt"], "ERROR");
            clients.push(conn);
        }
        assert!(!clients.is_empty(), "Discord unreachable");
        println!("presence shown for 20 s by {} client(s)", clients.len());
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}
