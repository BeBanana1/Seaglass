//! Pushkin, TIDAL's push service (#35): how the official clients keep to one stream per
//! account. Read in `tidal-sdk-web` (`player/src/internal/services/pushkin.ts`) and checked
//! live with the official Android app (`spike/pushkin.py`, `docs/tidal.md`).
//!
//! `POST v1/rt/connect` gives a WebSocket URL. On an explicit Play, the client sends
//! `USER_ACTION`; the server then sends `PRIVILEGED_SESSION_NOTIFICATION` to the account's
//! other clients, which pause. The server enforces nothing itself.
//!
//! The connection follows playback, not the sign-in: it opens when playback starts and
//! closes a while after it stops (a notification only matters while playing, and the
//! socket needs a ping every 2 s), or at once when the account changes (`follow.rs`). The URL is never logged, nor any error that could hold
//! it.

mod follow;
mod lifecycle;

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use super::api::API_V1;
use super::models::PlaybackTaken;
use super::{Result, TidalClient, TidalError};
use follow::{Follow, Heard, Waited};

/// The server drops a connection after 5 s without traffic (measured, no close frame).
const PING_INTERVAL: Duration = Duration::from_secs(2);
/// Nothing received (not even a pong) for this long: the connection is dead.
const SILENCE_TIMEOUT: Duration = Duration::from_secs(8);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// Largest message or frame taken from Pushkin (#270): its notifications are a few hundred
/// bytes.
const MAX_MESSAGE: usize = 64 * 1024;
const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// Longest device name kept (it ends up in a toast).
const MAX_DEVICE_CHARS: usize = 64;

/// What the player tells the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playback {
    /// Playback starts or resumes on an explicit Play: the other clients must stop.
    Claim,
    /// Playing without a new Play (gapless, next track): listen, claim nothing.
    Playing,
    /// Not playing anymore.
    Stopped,
}

/// Handle on the connection task; dropping it ends the task.
pub struct Pushkin {
    control: mpsc::UnboundedSender<Playback>,
}

impl Pushkin {
    /// Starts the connection task (idle until playback starts). Takeovers by another
    /// client come out of the receiver.
    pub fn start(tidal: Arc<TidalClient>) -> (Self, mpsc::Receiver<PlaybackTaken>) {
        let (control, control_rx) = mpsc::unbounded_channel();
        let (taken, taken_rx) = mpsc::channel(4);
        // End-to-end tests (#111): no WebSocket to fake, the playback stays local.
        if !cfg!(feature = "e2e") {
            tauri::async_runtime::spawn(run(tidal, control_rx, taken));
        }
        (Self { control }, taken_rx)
    }

    /// No connection: what would have been sent comes out of the receiver.
    #[cfg(all(test, desktop))]
    pub(crate) fn recorded() -> (Self, mpsc::UnboundedReceiver<Playback>) {
        let (control, sent) = mpsc::unbounded_channel();
        (Self { control }, sent)
    }

    /// Never waits: playback does not depend on the connection.
    pub fn send(&self, playback: Playback) {
        let _ = self.control.send(playback);
    }
}

// --- Messages ----------------------------------------------------------------------

/// What the client sends on an explicit Play; `started_at` in Unix ms.
fn user_action(started_at: i64) -> String {
    serde_json::json!({ "type": "USER_ACTION", "payload": { "startedAt": started_at } }).to_string()
}

#[derive(Debug, PartialEq, Eq)]
enum Incoming {
    Taken(PlaybackTaken),
    /// Fetch a new URL and reconnect.
    Reconnect,
    /// Anything else, kept by its type for the logs.
    Other(String),
}

#[derive(Deserialize)]
struct RawIncoming {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    payload: Option<RawNotification>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawNotification {
    #[serde(default)]
    client_display_name: Option<String>,
}

fn parse(text: &str) -> Incoming {
    let Ok(raw) = serde_json::from_str::<RawIncoming>(text) else {
        return Incoming::Other("(not JSON)".to_owned());
    };
    match raw.kind.as_str() {
        "PRIVILEGED_SESSION_NOTIFICATION" => Incoming::Taken(PlaybackTaken {
            device: raw
                .payload
                .and_then(|p| p.client_display_name)
                .map(|name| {
                    name.trim()
                        .chars()
                        .take(MAX_DEVICE_CHARS)
                        .collect::<String>()
                })
                .filter(|name| !name.is_empty()),
        }),
        "RECONNECT" => Incoming::Reconnect,
        other => Incoming::Other(other.chars().take(64).collect()),
    }
}

// --- Connection --------------------------------------------------------------------

#[derive(Deserialize)]
struct RtConnect {
    url: String,
}

impl TidalClient {
    /// Pushkin's WebSocket URL for the current session, refreshing the token once on a
    /// 401. Never logged.
    async fn pushkin_url(&self) -> Result<String> {
        let mut rejected: Option<String> = None;
        loop {
            let (token, _) = self.credentials(rejected.as_deref()).await?;
            let resp = self
                .http
                .post(super::e2e::route(format!("{API_V1}rt/connect")))
                .bearer_auth(&token)
                .header(CONTENT_TYPE, "application/json")
                .send()
                .await?;
            let status = resp.status();
            if status.as_u16() == 401 && rejected.is_none() {
                rejected = Some(token);
                continue;
            }
            if !status.is_success() {
                return Err(TidalError::Api {
                    status: status.as_u16(),
                    message: "rt/connect".to_owned(),
                });
            }
            let connect: RtConnect = resp.json().await?;
            return Ok(connect.url);
        }
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

enum Failure {
    /// No session: wait for the player.
    SignedOut,
    /// Network, server: retry with backoff.
    Retry(String),
}

async fn connect(tidal: &TidalClient) -> std::result::Result<Socket, Failure> {
    let url = match tidal.pushkin_url().await {
        Ok(url) => url,
        Err(TidalError::NotLoggedIn) => return Err(Failure::SignedOut),
        Err(e) => return Err(Failure::Retry(e.to_string())),
    };
    if !url.starts_with("wss://") {
        return Err(Failure::Retry("not a wss:// URL".to_owned()));
    }
    let request = url
        .as_str()
        .into_client_request()
        .map_err(|_| Failure::Retry("invalid URL".to_owned()))?;
    let tls = crate::tls::client().map_err(Failure::Retry)?;
    // Pushkin only sends small JSON notifications: tungstenite's default (64 MiB a message)
    // would let a broken or hostile peer fill memory (#270).
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let connecting = tokio_tungstenite::connect_async_tls_with_config(
        request,
        Some(config),
        false,
        Some(Connector::Rustls(tls)),
    );
    // Only a category of the error: its text may quote the URL.
    match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(Ok((socket, _))) => Ok(socket),
        Ok(Err(WsError::Http(response))) => Err(Failure::Retry(format!(
            "handshake refused ({})",
            response.status().as_u16()
        ))),
        Ok(Err(_)) => Err(Failure::Retry("handshake failed".to_owned())),
        Err(_) => Err(Failure::Retry("handshake timed out".to_owned())),
    }
}

/// How a connection ended.
enum End {
    /// No longer wanted (playback stopped long enough).
    Done,
    /// Lost or asked by the server: connect again.
    Lost,
    Reconnect,
    /// It was the connection of another account (#456).
    AccountChanged,
    /// The player is gone.
    Shutdown,
}

async fn run(
    tidal: Arc<TidalClient>,
    control: mpsc::UnboundedReceiver<Playback>,
    taken: mpsc::Sender<PlaybackTaken>,
) {
    let mut follow = Follow::new(&tidal, control);
    let mut backoff = MIN_BACKOFF;
    loop {
        // Seen before connecting: a change from here on makes the socket the former account's.
        follow.account_changed();
        while !follow.life.wanted(Instant::now()) {
            if follow.next().await.is_none() {
                return;
            }
            // Nothing to connect for in between: the next playback starts over.
            backoff = MIN_BACKOFF;
        }
        let socket = match connect(&tidal).await {
            Ok(socket) => socket,
            Err(Failure::SignedOut) => {
                follow.life.give_up();
                continue;
            }
            Err(Failure::Retry(reason)) => {
                tracing::debug!("Pushkin: not connected ({reason}), retry in {backoff:?}");
                let Some(next) = pause(&mut follow, backoff).await else {
                    return;
                };
                backoff = next;
                continue;
            }
        };
        tracing::debug!("Pushkin: connected");
        let connected_at = Instant::now();
        match connection(socket, &mut follow, &taken).await {
            End::Done => {
                tracing::debug!("Pushkin: closed, nothing playing");
                backoff = MIN_BACKOFF;
            }
            End::Reconnect => {
                tracing::debug!("Pushkin: reconnection asked");
                backoff = MIN_BACKOFF;
            }
            End::AccountChanged => {
                tracing::debug!("Pushkin: closed, the account changed");
                backoff = MIN_BACKOFF;
            }
            End::Lost => {
                backoff = backoff_after_loss(backoff, connected_at.elapsed());
                tracing::debug!("Pushkin: connection lost, retry in {backoff:?}");
                let Some(next) = pause(&mut follow, backoff).await else {
                    return;
                };
                backoff = next;
            }
            End::Shutdown => return,
        }
    }
}

/// Waits `backoff` before the next try; returns the wait after that one, `None` once the player is
/// gone.
async fn pause(follow: &mut Follow, backoff: Duration) -> Option<Duration> {
    match follow.wait(backoff).await {
        Waited::Over => Some((backoff * 2).min(MAX_BACKOFF)),
        Waited::OtherSession => Some(MIN_BACKOFF),
        Waited::Shutdown => None,
    }
}

/// Wait after a connection that was up for `lived`: the backoff starts over if it held, and
/// goes on growing if the server drops every connection right away (#290).
fn backoff_after_loss(backoff: Duration, lived: Duration) -> Duration {
    if lived >= MAX_BACKOFF {
        MIN_BACKOFF
    } else {
        backoff
    }
}

async fn connection(
    socket: Socket,
    follow: &mut Follow,
    taken: &mpsc::Sender<PlaybackTaken>,
) -> End {
    let (mut sink, mut stream) = socket.split();
    let mut ping = tokio::time::interval(PING_INTERVAL);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_seen = Instant::now();
    let end = loop {
        // Before the claim: it would go out on the former account's connection.
        if follow.account_changed() {
            break End::AccountChanged;
        }
        let now = Instant::now();
        if !follow.life.wanted(now) {
            break End::Done;
        }
        if follow.life.take_claim(now) {
            let message = Message::Text(user_action(now_ms()).into());
            if !sent(&mut sink, message).await {
                follow.life.keep_claim();
                break End::Lost;
            }
            tracing::debug!("Pushkin: USER_ACTION sent");
        }
        let linger = follow.life.lingers_until();
        tokio::select! {
            heard = follow.next() => match heard {
                Some(Heard::AccountChanged) => break End::AccountChanged,
                Some(_) => {}
                None => break End::Shutdown,
            },
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { break End::Lost };
                last_seen = Instant::now();
                match message {
                    Message::Text(text) => match parse(&text) {
                        Incoming::Taken(event) => {
                            if follow.life.ignores_notification(Instant::now()) {
                                tracing::debug!("Pushkin: notification right after our claim, ignored");
                            } else {
                                let _ = taken.try_send(event);
                            }
                        }
                        Incoming::Reconnect => break End::Reconnect,
                        Incoming::Other(kind) => tracing::debug!("Pushkin: unhandled message {kind}"),
                    },
                    Message::Close(_) => break End::Lost,
                    _ => {}
                }
            }
            _ = ping.tick() => {
                if last_seen.elapsed() >= SILENCE_TIMEOUT
                    || !sent(&mut sink, Message::Ping(Default::default())).await
                {
                    break End::Lost;
                }
            }
            () = sleep_until(linger), if linger.is_some() => {}
        }
    };
    if !matches!(end, End::Lost) {
        let _ = sent(&mut sink, Message::Close(None)).await;
    }
    end
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn sent(
    sink: &mut futures_util::stream::SplitSink<Socket, Message>,
    message: Message,
) -> bool {
    matches!(
        tokio::time::timeout(SEND_TIMEOUT, sink.send(message)).await,
        Ok(Ok(()))
    )
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backoff_starts_over_after_a_connection_that_held() {
        let long = Duration::from_secs(32);
        assert_eq!(
            backoff_after_loss(long, Duration::from_secs(3600)),
            MIN_BACKOFF
        );
        assert_eq!(backoff_after_loss(long, Duration::from_secs(5)), long);
    }

    /// Client end of a WebSocket, and what the server received on it until it closed.
    async fn socket() -> (Socket, tokio::task::JoinHandle<Vec<Message>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let mut received = Vec::new();
            while let Some(Ok(message)) = ws.next().await {
                received.push(message);
            }
            received
        });
        let (socket, _) = tokio_tungstenite::connect_async(format!("ws://{addr}"))
            .await
            .unwrap();
        (socket, server)
    }

    /// Signing out closes the connection at once instead of lingering, and nothing goes out on it
    /// anymore (#456).
    #[tokio::test]
    async fn the_connection_of_the_former_account_is_closed() {
        let actions = |received: &[Message]| received.iter().filter(|m| m.is_text()).count();
        let limit = Duration::from_secs(5);
        let (taken, _taken_rx) = mpsc::channel(1);

        // While it lingers, after a claim that did go out.
        let (mut follow, ends) = follow::tests::follow();
        let (client, server) = socket().await;
        ends.player.send(Playback::Claim).unwrap();
        follow.next().await;
        ends.player.send(Playback::Stopped).unwrap();
        let running = connection(client, &mut follow, &taken);
        let (end, ()) = tokio::join!(tokio::time::timeout(limit, running), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            ends.change_account();
        });
        assert!(matches!(end, Ok(End::AccountChanged)));
        let received = server.await.unwrap();
        assert_eq!(actions(&received), 1);
        assert!(received.last().unwrap().is_close());

        // Changed while it was connecting, with a claim waiting for it.
        let (mut follow, ends) = follow::tests::follow();
        let (client, server) = socket().await;
        ends.player.send(Playback::Claim).unwrap();
        follow.next().await;
        ends.change_account();
        let end = tokio::time::timeout(limit, connection(client, &mut follow, &taken)).await;
        assert!(matches!(end, Ok(End::AccountChanged)));
        assert_eq!(actions(&server.await.unwrap()), 0);
    }

    #[test]
    fn user_action_is_the_sdk_message() {
        let sent: serde_json::Value =
            serde_json::from_str(&user_action(1_795_622_116_388)).unwrap();
        assert_eq!(
            sent,
            serde_json::json!({"type": "USER_ACTION", "payload": {"startedAt": 1_795_622_116_388_i64}})
        );
    }

    #[test]
    fn a_notification_names_the_other_device() {
        // As received from the official Android app on 2026-11-25.
        let text = r#"{"payload":{"clientDisplayName":"Android","sessionId":"3bd295a2-bd99-4013-899b-bf2da212c95f"},"type":"PRIVILEGED_SESSION_NOTIFICATION"}"#;
        assert_eq!(
            parse(text),
            Incoming::Taken(PlaybackTaken {
                device: Some("Android".to_owned())
            })
        );
    }

    #[test]
    fn a_notification_without_a_usable_name_still_counts() {
        for payload in [
            r#"{"type":"PRIVILEGED_SESSION_NOTIFICATION"}"#,
            r#"{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{"clientDisplayName":null}}"#,
            r#"{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{"clientDisplayName":"  "}}"#,
        ] {
            assert_eq!(
                parse(payload),
                Incoming::Taken(PlaybackTaken { device: None }),
                "{payload}"
            );
        }
        let long = format!(
            r#"{{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{{"clientDisplayName":"{}"}}}}"#,
            "x".repeat(500)
        );
        let Incoming::Taken(PlaybackTaken { device: Some(name) }) = parse(&long) else {
            panic!("not a takeover");
        };
        assert_eq!(name.chars().count(), MAX_DEVICE_CHARS);
    }

    #[test]
    fn other_messages_are_told_apart() {
        assert_eq!(parse(r#"{"type":"RECONNECT"}"#), Incoming::Reconnect);
        assert_eq!(
            parse(r#"{"type":"SOMETHING_NEW","payload":{}}"#),
            Incoming::Other("SOMETHING_NEW".to_owned())
        );
        assert!(matches!(parse("not json"), Incoming::Other(_)));
    }

    /// `cargo test live_pushkin_stays_open -- --ignored --nocapture`: connects under the
    /// stored session and keeps the socket 12 s with the pings, sending no `USER_ACTION`
    /// (nothing else on the account is paused).
    #[tokio::test]
    #[ignore = "needs the network and a TIDAL session"]
    async fn live_pushkin_stays_open() {
        let tidal = super::super::live_tests::client().await;
        let Ok(socket) = connect(&tidal).await else {
            panic!("not connected");
        };
        let (mut sink, mut stream) = socket.split();
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut ping = tokio::time::interval(PING_INTERVAL);
        let mut pongs = 0;
        loop {
            tokio::select! {
                () = tokio::time::sleep_until(deadline) => break,
                _ = ping.tick() => assert!(sent(&mut sink, Message::Ping(Default::default())).await),
                incoming = stream.next() => match incoming {
                    Some(Ok(Message::Pong(_))) => pongs += 1,
                    Some(Ok(Message::Text(text))) => println!("received {:?}", parse(&text)),
                    Some(Ok(_)) => {}
                    _ => panic!("connection dropped after {pongs} pong(s)"),
                },
            }
        }
        println!("open for 12 s, {pongs} pong(s)");
        assert!(pongs >= 5);
    }
}
