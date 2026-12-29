//! Discord presence (gitea#215, desktop only): "Listening to Seaglass" with the current track.
//!
//! Off by default (`UiSettings::discord` setting). A task connects to the Discord app on the
//! computer when the setting is on, retries every 15 s if Discord is closed, and only sends the
//! activity when it changes (track, playback, jump).

mod activity;
mod ipc;

use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::watch;
use tokio::time::Instant;

use super::NowPlaying;
use activity::Activity;

/// Delay before retrying when Discord is closed or dropped the connection.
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
    tauri::async_runtime::spawn(run(client_id, rx, ENABLED.subscribe()));
    DiscordHandle { tx }
}

async fn run(
    client_id: String,
    mut playing: watch::Receiver<Option<NowPlaying>>,
    mut enabled: watch::Receiver<bool>,
) {
    loop {
        while !*enabled.borrow_and_update() {
            if enabled.changed().await.is_err() {
                return;
            }
        }
        match ipc::open(&client_id).await {
            Ok(mut conn) => {
                tracing::info!("Discord connected");
                match session(&mut conn, &mut playing, &mut enabled, MIN_INTERVAL).await {
                    End::Disabled => continue,
                    End::Stopped => return,
                    End::Lost(e) => tracing::info!("Discord : {e}"),
                }
            }
            Err(e) => tracing::debug!("{e}"),
        }
        tokio::select! {
            _ = tokio::time::sleep(RETRY) => {}
            r = enabled.changed() => if r.is_err() { return; },
        }
    }
}

enum End {
    Disabled,
    Stopped,
    Lost(ipc::IpcError),
}

/// Sends the activity each time it changes, at most once per `interval`.
async fn session<S>(
    conn: &mut ipc::Connection<S>,
    playing: &mut watch::Receiver<Option<NowPlaying>>,
    enabled: &mut watch::Receiver<bool>,
    interval: Duration,
) -> End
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
                    if let Err(e) = conn
                        .set_activity(next.as_ref().map(Activity::to_json))
                        .await
                    {
                        return End::Lost(e);
                    }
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
                    return End::Stopped;
                }
                dirty = true;
            }
            r = enabled.changed() => {
                if r.is_err() {
                    return End::Stopped;
                }
                if !*enabled.borrow_and_update() {
                    return End::Disabled;
                }
            }
            frame = conn.recv() => {
                let Some(frame) = frame else {
                    return End::Lost(ipc::IpcError::Closed);
                };
                if let Err(e) = conn.handle(frame).await {
                    return End::Lost(e);
                }
            }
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
    async fn turns(mut session: Pin<&mut impl Future<Output = End>>, time: Duration) -> usize {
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
        let (_enabled, mut enabled) = watch::channel(true);
        let mut session = pin!(session(&mut conn, &mut state, &mut enabled, INTERVAL));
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

    /// Against the real Discord (running on the computer, `DISCORD_CLIENT_ID` in `.env`): `cargo
    /// test live_discord -- --ignored --nocapture`, then look at the profile.
    #[tokio::test]
    #[ignore]
    async fn live_discord() {
        let id = client_id().expect("DISCORD_CLIENT_ID missing from .env");
        let mut conn = ipc::open(&id).await.expect("Discord unreachable");
        let np = playing(PlaybackStatus::Playing);
        let activity = activity::desired(Some(&np), None, now_ms()).unwrap();
        conn.set_activity(Some(activity.to_json())).await.unwrap();
        let reply = tokio::time::timeout(Duration::from_secs(5), conn.recv())
            .await
            .expect("no reply")
            .expect("connection closed");
        println!("reply: {}", reply.payload);
        assert_eq!(reply.payload["cmd"], "SET_ACTIVITY");
        assert_ne!(reply.payload["evt"], "ERROR");
        println!("presence shown for 20 s");
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}
