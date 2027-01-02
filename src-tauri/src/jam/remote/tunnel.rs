//! The PC's tunnel on the relay (gitea#430): the linked phone reaches it away from the local
//! network for the playback handoff and the listening history.
//!
//! The PC connects outbound to `/device` with an id and a secret it generated (kept with
//! the remote control settings); each call from the phone arrives encrypted
//! (`handoff::sealed`), is decrypted here then served by the same API as on the local
//! network (code, limits, rights), and the response goes back encrypted. Only the phone's
//! routes get through: never the page nor the remote control's commands.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::Instant;
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use super::RemoteSite;
use super::api::{Owner, Remote};
use crate::handoff::sealed::{self, Refused, Replay, TunnelKey};
use crate::jam::protocol::{FromDevice, ToDevice};
use crate::jam::relay::{RelayConfig, first_text, ticks};
use crate::tls;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READY_TIMEOUT: Duration = Duration::from_secs(10);
/// The relay pings every 20 s: with nothing from it for this long, the connection is lost. No ping
/// from here (#457): the relay does not read a PC whose phone asks for nothing, they would pile up.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const IDLE_CHECK: Duration = Duration::from_secs(20);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// Leaves the PC time to answer before the relay's own timeout (30 s).
const ANSWER_TIMEOUT: Duration = Duration::from_secs(25);
/// A lasting error (key refused, id taken): retry, but rarely.
const FAILED_BACKOFF: Duration = Duration::from_secs(10 * 60);
/// Longest packet a relay passes on (8 MiB up to its version 0.2.10, 6 since), with room for its
/// JSON envelope: past it, the connection closes.
const MAX_TUNNEL_MESSAGE: usize = 8 * 1024 * 1024 + 4096;
/// The relay's refusal when the address has all its tunnels, which may not last: after a "New code",
/// the relay counts the former one for up to 40 s, until it sees it closed.
const TOO_MANY_DEVICES: &str = "too many devices from this address";
/// Past this, the address really has all its tunnels: a lasting error.
const FULL_PATIENCE: Duration = Duration::from_secs(60);
const MAX_INFLIGHT_REQUESTS: usize = 8;

/// Verifies that the relay's `Ready { url }` matches the configured relay origin and
/// points to `/d/<settings.id>` with HTTPS (or loopback HTTP in tests).
fn ready_url_matches(config: &RelayConfig, settings: &TunnelSettings, raw: &str) -> bool {
    crate::handoff::valid_relay_url(raw).is_some()
        && config.serves(raw, &format!("/d/{}", settings.id))
}

/// The PC's identity on the relay and the key shared with the phone, kept in the remote
/// control settings.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TunnelSettings {
    pub id: String,
    pub secret: String,
    /// ChaCha20-Poly1305 key in hexadecimal; changed alone at each "Link a phone", with the rest
    /// at each "New code".
    pub key: String,
}

/// Nothing of it may end up in a log, its id included (`logs::file::redact`).
impl fmt::Debug for TunnelSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TunnelSettings").finish_non_exhaustive()
    }
}

impl TunnelSettings {
    pub fn new() -> Self {
        Self {
            id: sealed::new_token(),
            secret: sealed::new_token(),
            key: sealed::new_key(),
        }
    }

    /// Settings read back: `None` if they are damaged (new ones are generated).
    pub fn checked(self) -> Option<Self> {
        let token = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
        (token(&self.id) && token(&self.secret) && TunnelKey::parse(&self.key).is_some())
            .then_some(self)
    }
}

/// What the phone learns on the local network to go through the relay.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayRoute {
    /// `https://<relais>/d/<id>`.
    pub url: String,
    pub key: String,
}

impl fmt::Debug for RelayRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelayRoute").finish_non_exhaustive()
    }
}

/// Routes served by the tunnel.
fn allowed(path: &str) -> bool {
    path == "/api/join" || path.starts_with("/api/handoff/") || path.starts_with("/api/plays/")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The tunnel decrypts, checks and serves a packet; returns (relay status, body).
async fn answer<R: Remote>(
    owner: &Owner,
    remote: &R,
    key: &TunnelKey,
    tunnel: &str,
    replay: &Mutex<Replay>,
    ip: IpAddr,
    packet: &str,
) -> (u16, String) {
    // Before opening it, like on the local network (`api/lan.rs`). A blocked address is only refused
    // once its packet is open (`Owner::check_code`): a refusal that is not sealed reads as "computer
    // not on the relay" on the phone, instead of "too many attempts".
    if !owner.allow_sealed(ip) {
        return (429, r#"{"error":"slow"}"#.to_owned());
    }
    let Some((request, nonce)) = sealed::open_request(key, tunnel, packet) else {
        // Wrong key (phone linked before the last "Link a phone") or damaged packet.
        return (403, r#"{"error":"key"}"#.to_owned());
    };
    let now = now_ms();
    let verdict = replay
        .lock()
        .map_err(|_| Refused::Seen)
        .and_then(|mut r| r.check(nonce, request.at, now));
    if verdict == Err(Refused::Seen) {
        owner.record_failure(ip);
    }
    let response = if let Err(refused) = verdict {
        sealed::Response {
            status: 409,
            body: match refused {
                // Like on the local network (`api/lan.rs`): the phone tries again with this
                // computer's time. Sealed for its request, so the relay cannot forge it (#350).
                Refused::Stale => serde_json::json!({ "error": "clock", "now": now }).to_string(),
                Refused::Seen => r#"{"error":"replay"}"#.to_owned(),
            },
        }
    } else if !allowed(&request.path) {
        sealed::Response {
            status: 404,
            body: r#"{"error":"not_found"}"#.to_owned(),
        }
    } else {
        let served = tokio::time::timeout(
            ANSWER_TIMEOUT,
            owner.api(
                &request.path,
                Some(&request.code),
                request.body.as_bytes(),
                ip,
                remote,
            ),
        )
        .await;
        match served {
            Ok(r) => sealed::Response {
                status: r.status,
                body: String::from_utf8_lossy(&r.body).into_owned(),
            },
            Err(_) => sealed::Response {
                status: 502,
                body: r#"{"error":"backend"}"#.to_owned(),
            },
        }
    };
    (200, sealed::seal_response(key, tunnel, &nonce, &response))
}

enum Failure {
    /// Retry soon (network).
    Retry,
    /// `TOO_MANY_DEVICES`: retry soon, then rarely.
    Full,
    /// Refused by the relay (build key, id taken): retry rarely.
    Refused(String),
}

/// Keeps the tunnel open until the task is cancelled. The online address is given to
/// `Owner` once the relay is ready (`None` during outages).
pub(super) async fn run<R: Remote>(
    config: RelayConfig,
    settings: TunnelSettings,
    site: Arc<RemoteSite<R>>,
) {
    let Some(key) = TunnelKey::parse(&settings.key) else {
        return;
    };
    let replay = Arc::new(Mutex::new(Replay::default()));
    let mut backoff = Duration::from_secs(1);
    let mut full_since = None;
    loop {
        let result = session(&config, &settings, &key, &site, &replay).await;
        site.owner.set_relay(None);
        if !matches!(result, Err(Failure::Full)) {
            full_since = None;
        }
        let wait = match result {
            Ok(()) => {
                backoff = Duration::from_secs(1);
                backoff
            }
            Err(Failure::Retry) => backoff,
            Err(Failure::Full) => {
                let first = full_since.is_none();
                let since = *full_since.get_or_insert_with(Instant::now);
                wait_when_full(first, since.elapsed(), backoff)
            }
            Err(Failure::Refused(reason)) => {
                tracing::warn!("Relay tunnel refused: {reason}");
                FAILED_BACKOFF
            }
        };
        tokio::time::sleep(wait).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

/// What to do about the relay's refusal.
fn refusal(message: String) -> Failure {
    if message == TOO_MANY_DEVICES {
        Failure::Full
    } else {
        Failure::Refused(message)
    }
}

/// Wait before the next try while the address has had all its tunnels for `full_for`. Logged on the
/// `first` refusal, then once it lasts.
fn wait_when_full(first: bool, full_for: Duration, backoff: Duration) -> Duration {
    if full_for >= FULL_PATIENCE {
        tracing::warn!("Relay tunnel refused: {TOO_MANY_DEVICES}");
        return FAILED_BACKOFF;
    }
    if first {
        tracing::info!("Relay tunnel: {TOO_MANY_DEVICES}, trying again");
    }
    backoff
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn session<R: Remote>(
    config: &RelayConfig,
    settings: &TunnelSettings,
    key: &TunnelKey,
    site: &Arc<RemoteSite<R>>,
    replay: &Arc<Mutex<Replay>>,
) -> Result<(), Failure> {
    let url = config.device_url();
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| Failure::Refused(e.to_string()))?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", config.key))
        .map_err(|e| Failure::Refused(e.to_string()))?;
    request.headers_mut().insert("authorization", bearer);
    let connector = if url.starts_with("wss://") {
        Some(Connector::Rustls(tls::client().map_err(Failure::Refused)?))
    } else {
        None
    };
    let ws_config = WebSocketConfig::default()
        .max_message_size(Some(MAX_TUNNEL_MESSAGE))
        .max_frame_size(Some(MAX_TUNNEL_MESSAGE));
    let connecting = tokio_tungstenite::connect_async_tls_with_config(
        request,
        Some(ws_config),
        false,
        connector,
    );
    let socket: Socket = match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(WsError::Http(response))) if response.status() == 401 => {
            return Err(Failure::Refused("relay key refused".into()));
        }
        // Relay not up to date yet (no `/device`): nothing to do before it is redeployed.
        Ok(Err(WsError::Http(response))) if response.status() == 404 => {
            return Err(Failure::Refused("relay without device tunnels".into()));
        }
        Ok(Err(e)) => {
            tracing::debug!("Tunnel : {e}");
            return Err(Failure::Retry);
        }
        Err(_) => return Err(Failure::Retry),
    };
    let (mut sink, mut stream) = socket.split();
    let hello = FromDevice::Hello {
        id: settings.id.clone(),
        secret: settings.secret.clone(),
    };
    send(&mut sink, &hello).await?;
    let ready = first_text(&mut stream, READY_TIMEOUT)
        .await
        .and_then(|text| serde_json::from_str::<ToDevice>(&text).ok())
        .ok_or(Failure::Retry)?;
    match ready {
        ToDevice::Ready { url } => {
            if !ready_url_matches(config, settings, &url) {
                tracing::warn!("Relay tunnel refused unexpected route");
                return Err(Failure::Refused("invalid relay route".into()));
            }
            tracing::info!("Relay tunnel open");
            site.owner.set_relay(Some(RelayRoute {
                url,
                key: settings.key.clone(),
            }));
        }
        ToDevice::Error { message } => return Err(refusal(message)),
        ToDevice::Request { .. } => return Err(Failure::Retry),
    }

    let (replies, mut outbox) = mpsc::channel::<FromDevice>(16);
    let slots = Arc::new(Semaphore::new(MAX_INFLIGHT_REQUESTS));
    let mut idle = ticks(IDLE_CHECK);
    let mut last_seen = Instant::now();
    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { return Ok(()) };
                last_seen = Instant::now();
                match message {
                    Message::Text(text) => match serde_json::from_str::<ToDevice>(&text) {
                        Ok(ToDevice::Request { rid, client, body }) => {
                            let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
                                let _ = replies.try_send(FromDevice::Response {
                                    rid,
                                    status: 503,
                                    body: r#"{"error":"busy"}"#.to_owned(),
                                });
                                continue;
                            };
                            // Address seen by the relay: the PC's limits count it.
                            let ip = client.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
                            let (site, replay) = (Arc::clone(site), Arc::clone(replay));
                            let (key, tunnel, replies) =
                                (key.clone(), settings.id.clone(), replies.clone());
                            tokio::spawn(async move {
                                let _permit = permit;
                                let (status, body) =
                                    answer(&site.owner, &site.remote, &key, &tunnel, &replay, ip, &body).await;
                                let _ = replies.send(FromDevice::Response { rid, status, body }).await;
                            });
                        }
                        Ok(ToDevice::Error { message }) => {
                            tracing::info!("Tunnel : {message}");
                            return Ok(());
                        }
                        _ => {}
                    },
                    Message::Close(_) => return Ok(()),
                    _ => {}
                }
            }
            reply = outbox.recv() => {
                if let Some(reply) = reply
                    && send(&mut sink, &reply).await.is_err()
                {
                    return Ok(());
                }
            }
            _ = idle.tick() => {
                if last_seen.elapsed() >= IDLE_TIMEOUT {
                    return Ok(());
                }
            }
        }
    }
}

async fn send(
    sink: &mut futures_util::stream::SplitSink<Socket, Message>,
    message: &FromDevice,
) -> Result<(), Failure> {
    let text = serde_json::to_string(message).map_err(|_| Failure::Retry)?;
    match tokio::time::timeout(
        Duration::from_secs(30),
        sink.send(Message::Text(text.into())),
    )
    .await
    {
        Ok(Ok(())) => Ok(()),
        _ => Err(Failure::Retry),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_checked() {
        let fresh = TunnelSettings::new();
        assert_eq!(fresh.clone().checked(), Some(fresh.clone()));
        assert!(
            TunnelSettings {
                key: "abc".into(),
                ..fresh.clone()
            }
            .checked()
            .is_none()
        );
        assert!(
            TunnelSettings {
                id: "court".into(),
                ..fresh
            }
            .checked()
            .is_none()
        );
    }

    #[test]
    fn a_full_address_is_tried_again_soon_then_rarely() {
        assert!(matches!(refusal(TOO_MANY_DEVICES.into()), Failure::Full));
        let taken = refusal("identifier already in use".into());
        assert!(matches!(taken, Failure::Refused(_)));

        // The relay may count the former tunnel for 40 s: a try must come later than that.
        let (mut at, mut backoff) = (Duration::ZERO, Duration::from_secs(1));
        let mut last_soon = at;
        loop {
            let wait = wait_when_full(at.is_zero(), at, backoff);
            if wait == FAILED_BACKOFF {
                break;
            }
            at += wait;
            last_soon = at;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
        assert!(last_soon > Duration::from_secs(40), "{last_soon:?}");
        assert!(last_soon <= FULL_PATIENCE + MAX_BACKOFF, "{last_soon:?}");
    }

    #[test]
    fn only_the_phone_routes_pass() {
        assert!(allowed("/api/join"));
        assert!(allowed("/api/handoff/take"));
        assert!(allowed("/api/plays/sync"));
        for path in ["/api/next", "/api/state", "/api/search", "/api/relay", "/"] {
            assert!(!allowed(path), "{path}");
        }
    }

    #[test]
    fn ready_route_must_match_configured_relay() {
        let settings = TunnelSettings::new();
        let cfg = RelayConfig {
            url: "wss://jam.example/sub/host".into(),
            key: "k".into(),
        };
        assert!(ready_url_matches(
            &cfg,
            &settings,
            &format!("https://jam.example/sub/d/{}", settings.id)
        ));
        assert!(!ready_url_matches(
            &cfg,
            &settings,
            &format!("https://evil.example/sub/d/{}", settings.id)
        ));
        assert!(!ready_url_matches(
            &cfg,
            &settings,
            &format!("http://jam.example/sub/d/{}", settings.id)
        ));
        assert!(!ready_url_matches(
            &cfg,
            &settings,
            "https://jam.example/sub/d/0123456789abcdef0123456789abcdef"
        ));
    }
}
