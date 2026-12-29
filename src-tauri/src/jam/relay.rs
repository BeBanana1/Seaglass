//! Online Jam (gitea#25, step 3b): the app connects to the relay (`relay/`) over an outgoing
//! WebSocket, with no port open on the host's side. The guests' calls arrive as `request`,
//! go through the same core as the local Jam (`api.rs`) and leave as `response`; the state
//! is pushed to the relay when it changes.
//!
//! Cut (mobile network, sleep): reconnection at increasing intervals (1 s to 30 s) with the
//! relay's resume, which keeps the same address and the same QR code for 30 min (since
//! 0.4.85). Beyond that, the relay opens a new Jam: the address changes and the UI is told.
//! Stopped by the host, the Jam is closed on the relay instead of waiting there (#410).

use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, Stream, StreamExt};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::time::Instant;
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Error as WsError, Message, Utf8Bytes};

use super::api::{BACKEND_TIMEOUT, Backend, Core};
use super::protocol::{FromHost, Resume, ToHost};
use super::server::{PUSH_INTERVAL, wait_change};
use crate::i18n::{tr, trf};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READY_TIMEOUT: Duration = Duration::from_secs(10);
const PING_INTERVAL: Duration = Duration::from_secs(20);
/// With no message from the relay for this long, the connection is lost.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const MAX_RELAY_MESSAGE: usize = 256 * 1024;
const MAX_INFLIGHT_REQUESTS: usize = 32;

#[derive(Clone, PartialEq, Eq)]
pub struct RelayConfig {
    /// `wss://…/host` (or `ws://` for a local test relay).
    pub url: String,
    pub key: String,
}

impl fmt::Debug for RelayConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelayConfig")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

impl RelayConfig {
    /// The Settings relay, otherwise the built-in one (gitea#452, see `relay_settings`). `None`
    /// without a relay: only the local Jam is offered.
    pub fn current() -> Option<Self> {
        super::relay_settings::config()
    }

    /// Device tunnel (gitea#430): same relay, `/device` instead of `/host`.
    pub fn device_url(&self) -> String {
        match self.url.strip_suffix("/host") {
            Some(base) => format!("{base}/device"),
            None => format!("{}/device", self.url.trim_end_matches('/')),
        }
    }

    /// True if `raw` is `path` on this very relay, and nothing more: an address given by the
    /// relay is only shown (QR code) or passed on if it leads back to it. `RELAY_PUBLIC_URL`
    /// is therefore the address set in the app.
    pub fn serves(&self, raw: &str, path: &str) -> bool {
        let (Ok(url), Ok(relay)) = (reqwest::Url::parse(raw), reqwest::Url::parse(&self.url))
        else {
            return false;
        };
        let scheme = match relay.scheme() {
            "wss" => "https",
            "ws" => "http",
            _ => return false,
        };
        let base = relay.path().strip_suffix("/host").unwrap_or(relay.path());
        url.scheme() == scheme
            && url.host_str().is_some()
            && url.host_str() == relay.host_str()
            && url.port_or_known_default() == relay.port_or_known_default()
            && url.path() == format!("{}{path}", base.trim_end_matches('/'))
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    }
}

/// Identifier or secret drawn by the relay (32 hexadecimal characters today).
fn is_token(s: &str) -> bool {
    (32..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The relay's first `Text`, within `timeout` in all, whatever other frames come before it.
/// `None` if it does not come: too late, connection closed or lost.
pub(super) async fn first_text<S>(stream: &mut S, timeout: Duration) -> Option<Utf8Bytes>
where
    S: Stream<Item = Result<Message, WsError>> + Unpin,
{
    let deadline = Instant::now() + timeout;
    loop {
        match tokio::time::timeout_at(deadline, stream.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => return Some(text),
            Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) | Err(_) => return None,
            Ok(Some(Ok(_))) => {}
        }
    }
}

/// Ticks of a connection that has just opened, the first one after `period`. One that comes late
/// (computer asleep, long send) pushes back the next ones instead of being followed by all those
/// missed.
pub(super) fn ticks(period: Duration) -> tokio::time::Interval {
    let mut ticks = tokio::time::interval_at(Instant::now() + period, period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticks
}

/// What the connection announces to `JamState` (address, state for the UI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayEvent {
    Connecting,
    /// Jam open (or resumed with the same address if `resumed`).
    Ready {
        url: String,
        resumed: bool,
    },
    /// Connection lost or refused for now: trying again.
    Lost {
        reason: Option<String>,
    },
    /// Final refusal (key refused): the online Jam stops.
    Failed {
        reason: String,
    },
}

pub type Notify = Arc<dyn Fn(RelayEvent) + Send + Sync>;

enum Failure {
    Retry(Option<String>),
    Fatal(String),
}

/// Returns once the Jam is stopped.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    if stop.wait_for(|stop| *stop).await.is_err() {
        // Nothing left to stop it: the task goes on until it is cancelled.
        std::future::pending::<()>().await;
    }
}

/// Keeps the Jam open on the relay until `stop`: it is then closed there, without a word to
/// `notify`. That takes as long as the relay does to answer: the caller sets a limit.
#[allow(clippy::too_many_arguments)]
pub async fn run<B: Backend>(
    config: RelayConfig,
    code: String,
    core: Arc<Core>,
    backend: Arc<B>,
    mut changes: Option<watch::Receiver<u64>>,
    mut stop: watch::Receiver<bool>,
    notify: Notify,
) {
    let silenced = stop.clone();
    let notify: Notify = Arc::new(move |event| {
        if !*silenced.borrow() {
            notify(event);
        }
    });
    let mut resume: Option<Resume> = None;
    let mut backoff = Duration::from_secs(1);
    loop {
        notify(RelayEvent::Connecting);
        match session(
            &config,
            &code,
            &core,
            &backend,
            &mut changes,
            &mut stop,
            &mut resume,
            &notify,
        )
        .await
        {
            Ok(End::Closed) => return,
            // Connection established then lost: go again quickly.
            Ok(End::Lost) => {
                backoff = Duration::from_secs(1);
                notify(RelayEvent::Lost { reason: None });
            }
            Err(Failure::Retry(reason)) => notify(RelayEvent::Lost { reason }),
            Err(Failure::Fatal(reason)) => {
                tracing::warn!("Online Jam stopped: {reason}");
                notify(RelayEvent::Failed { reason });
                return;
            }
        }
        if *stop.borrow() {
            return;
        }
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            // The Jam may be waiting on the relay: one last connection to close it.
            () = stopped(&mut stop) => if resume.is_none() { return },
        }
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

fn unreachable_relay() -> Failure {
    Failure::Retry(Some(
        tr("relais injoignable", "relay unreachable").to_owned(),
    ))
}

/// How an established connection (Jam ready) ended.
enum End {
    Lost,
    /// The Jam was stopped, and the relay told.
    Closed,
}

/// One connection: `Ok` if it was established.
#[allow(clippy::too_many_arguments)]
async fn session<B: Backend>(
    config: &RelayConfig,
    code: &str,
    core: &Arc<Core>,
    backend: &Arc<B>,
    changes: &mut Option<watch::Receiver<u64>>,
    stop: &mut watch::Receiver<bool>,
    resume: &mut Option<Resume>,
    notify: &Notify,
) -> Result<End, Failure> {
    let mut request = config
        .url
        .as_str()
        .into_client_request()
        .map_err(|e| Failure::Fatal(e.to_string()))?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", config.key))
        .map_err(|e| Failure::Fatal(e.to_string()))?;
    request.headers_mut().insert("authorization", bearer);
    let connector = if config.url.starts_with("wss://") {
        Some(Connector::Rustls(
            crate::tls::client().map_err(Failure::Fatal)?,
        ))
    } else {
        None
    };
    let ws_config = WebSocketConfig::default()
        .max_message_size(Some(MAX_RELAY_MESSAGE))
        .max_frame_size(Some(MAX_RELAY_MESSAGE));
    let connecting =
        tokio_tungstenite::connect_async_tls_with_config(request, Some(ws_config), true, connector);
    let socket = match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(Ok((socket, _))) => socket,
        Ok(Err(WsError::Http(response))) if response.status() == 401 => {
            return Err(Failure::Fatal(
                tr("clé du relais refusée", "relay key refused").to_owned(),
            ));
        }
        Ok(Err(e)) => {
            tracing::info!("relay: {e}");
            return Err(unreachable_relay());
        }
        Err(_) => return Err(unreachable_relay()),
    };
    let (mut sink, mut stream) = socket.split();

    let hello = FromHost::Hello {
        code: code.to_owned(),
        resume: resume.clone(),
    };
    send(&mut sink, &hello).await?;
    let ready = first_text(&mut stream, READY_TIMEOUT)
        .await
        .and_then(|text| serde_json::from_str::<ToHost>(&text).ok())
        .ok_or_else(unreachable_relay)?;
    match ready {
        ToHost::Ready {
            id,
            secret,
            url,
            resumed,
        } => {
            let expected =
                is_token(&id) && is_token(&secret) && config.serves(&url, &format!("/j/{id}/"));
            if !expected {
                return Err(Failure::Fatal(
                    tr(
                        "le relais annonce une autre adresse que la sienne",
                        "the relay gives an address other than its own",
                    )
                    .to_owned(),
                ));
            }
            *resume = Some(Resume { id, secret });
            tracing::info!("Online Jam {}", if resumed { "resumed" } else { "opened" });
            notify(RelayEvent::Ready { url, resumed });
        }
        // Relay full, too many Jams from this address: try again later.
        ToHost::Error { message } => {
            return Err(Failure::Retry(Some(trf!(
                "refusé par le relais : {}",
                "refused by the relay: {}",
                refusal(&message)
            ))));
        }
        ToHost::Request { .. } => return Err(unreachable_relay()),
    }
    // Stopped meanwhile: closed at once, without the state nor anything else.
    if *stop.borrow() {
        close(&mut sink, &mut stream).await;
        return Ok(End::Closed);
    }

    let (replies, mut outbox) = mpsc::channel::<FromHost>(64);
    let slots = Arc::new(Semaphore::new(MAX_INFLIGHT_REQUESTS));
    let mut push = tokio::time::interval(PUSH_INTERVAL);
    let mut ping = ticks(PING_INTERVAL);
    let mut last_seen = Instant::now();
    let mut last_state = String::new();
    if let Some(rx) = changes.as_mut() {
        rx.borrow_and_update();
    }
    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { return Ok(End::Lost) };
                last_seen = Instant::now();
                match message {
                    Message::Text(text) => match serde_json::from_str::<ToHost>(&text) {
                        Ok(ToHost::Request { rid, client, path, code, body }) => {
                            let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
                                let _ = replies.try_send(FromHost::Response {
                                    rid,
                                    status: 503,
                                    body: r#"{"error":"busy"}"#.to_owned(),
                                });
                                continue;
                            };
                            let ip = client.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
                            let core = Arc::clone(core);
                            let backend = Arc::clone(backend);
                            let replies = replies.clone();
                            tokio::spawn(async move {
                                let _permit = permit;
                                let answer = tokio::time::timeout(
                                    BACKEND_TIMEOUT,
                                    core.api(&path, code.as_deref(), body.as_bytes(), ip, &*backend),
                                )
                                .await;
                                let (status, body) = match answer {
                                    Ok(r) => (r.status, String::from_utf8_lossy(&r.body).into_owned()),
                                    Err(_) => (502, r#"{"error":"backend"}"#.to_owned()),
                                };
                                let _ = replies.send(FromHost::Response { rid, status, body }).await;
                            });
                        }
                        // Jam closed by the relay (12 h): the resume will fail, new Jam.
                        Ok(ToHost::Error { message }) => {
                            tracing::info!("relay: {message}");
                            return Ok(End::Lost);
                        }
                        _ => {}
                    },
                    Message::Close(_) => return Ok(End::Lost),
                    _ => {}
                }
            }
            reply = outbox.recv() => {
                if let Some(reply) = reply
                    && send(&mut sink, &reply).await.is_err()
                {
                    return Ok(End::Lost);
                }
            }
            _ = push.tick() => {
                if let Some(state) = core.state_json(&**backend).await
                    && state != last_state
                {
                    if send(&mut sink, &FromHost::State { data: state.clone() }).await.is_err() {
                        return Ok(End::Lost);
                    }
                    last_state = state;
                }
            }
            () = core.refresh.notified() => push.reset_immediately(),
            () = wait_change(changes) => push.reset_immediately(),
            () = stopped(stop) => {
                close(&mut sink, &mut stream).await;
                return Ok(End::Closed);
            }
            _ = ping.tick() => {
                if last_seen.elapsed() >= IDLE_TIMEOUT {
                    return Ok(End::Lost);
                }
                let ping = sink.send(Message::Ping(Default::default()));
                if !matches!(tokio::time::timeout(Duration::from_secs(10), ping).await, Ok(Ok(()))) {
                    return Ok(End::Lost);
                }
            }
        }
    }
}

type Sink = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    Message,
>;

/// A refusal of the relay in the app's language: the relay sends it in English since 0.2.2
/// (#270), in French before. Any other text is shown as is.
fn refusal(message: &str) -> String {
    match message {
        "relay full" | "relais complet" => tr("relais complet", "relay full"),
        "too many Jams open from this address" | "trop de Jams ouvertes depuis cette adresse" => {
            tr(
                "trop de Jams ouvertes depuis cette adresse",
                "too many Jams open from this address",
            )
        }
        "too many Jams created from this address" | "trop de Jams créées depuis cette adresse" => {
            tr(
                "trop de Jams créées depuis cette adresse",
                "too many Jams created from this address",
            )
        }
        other => other,
    }
    .to_owned()
}

/// Tells the relay that the Jam is over, then waits for it to end the connection: cut any
/// earlier, the message could be lost on the way.
async fn close<S>(sink: &mut Sink, stream: &mut S)
where
    S: Stream<Item = Result<Message, WsError>> + Unpin,
{
    if send(sink, &FromHost::Close).await.is_ok() && sink.close().await.is_ok() {
        while let Some(Ok(_)) = stream.next().await {}
    }
}

async fn send(sink: &mut Sink, message: &FromHost) -> Result<(), Failure> {
    let text = serde_json::to_string(message).map_err(|e| Failure::Fatal(e.to_string()))?;
    match tokio::time::timeout(
        Duration::from_secs(10),
        sink.send(Message::Text(text.into())),
    )
    .await
    {
        Ok(Ok(())) => Ok(()),
        _ => Err(Failure::Retry(None)),
    }
}

#[cfg(test)]
// tungstenite's handshake error response is big: unimportant here.
#[allow(clippy::result_large_err)]
mod tests {
    use super::*;
    use crate::jam::testing::Fake;
    use std::sync::Mutex;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::WebSocketStream;
    use tokio_tungstenite::tungstenite::handshake::server::{
        ErrorResponse, Request, Response as HandshakeResponse,
    };

    const CODE: &str = "AB23CD";
    const KEY: &str = "cle-de-test";
    const ID: &str = "0123456789abcdef0123456789abcdef";
    const SECRET: &str = "fedcba9876543210fedcba9876543210";

    type Relay = WebSocketStream<TcpStream>;

    /// Accepts a host while checking its key, like the relay.
    async fn accept(listener: &TcpListener) -> Result<Relay, ()> {
        let (stream, _) = listener.accept().await.unwrap();
        let check = |request: &Request, response: HandshakeResponse| {
            let auth = request.headers().get("authorization");
            if auth.and_then(|v| v.to_str().ok()) == Some(&format!("Bearer {KEY}")) {
                Ok(response)
            } else {
                let mut refused = ErrorResponse::new(None);
                *refused.status_mut() =
                    tokio_tungstenite::tungstenite::http::StatusCode::UNAUTHORIZED;
                Err(refused)
            }
        };
        tokio_tungstenite::accept_hdr_async(stream, check)
            .await
            .map_err(|_| ())
    }

    async fn receive(relay: &mut Relay) -> FromHost {
        loop {
            let message = tokio::time::timeout(Duration::from_secs(5), relay.next())
                .await
                .expect("nothing received from the host")
                .unwrap()
                .unwrap();
            if let Message::Text(text) = message {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    /// `ready` of the test relay listening on `addr`.
    fn ready(addr: std::net::SocketAddr, resumed: bool) -> ToHost {
        ToHost::Ready {
            id: ID.into(),
            secret: SECRET.into(),
            url: format!("http://{addr}/j/{ID}/"),
            resumed,
        }
    }

    async fn emit(relay: &mut Relay, message: &ToHost) {
        let text = serde_json::to_string(message).unwrap();
        relay.send(Message::Text(text.into())).await.unwrap();
    }

    fn start_with_changes(
        addr: std::net::SocketAddr,
        key: &str,
        fake: Arc<Fake>,
        changes: Option<watch::Receiver<u64>>,
    ) -> (Arc<Mutex<Vec<RelayEvent>>>, tokio::task::JoinHandle<()>) {
        let (_, stop) = watch::channel(false);
        start_stoppable(addr, key, fake, changes, stop)
    }

    fn start_stoppable(
        addr: std::net::SocketAddr,
        key: &str,
        fake: Arc<Fake>,
        changes: Option<watch::Receiver<u64>>,
        stop: watch::Receiver<bool>,
    ) -> (Arc<Mutex<Vec<RelayEvent>>>, tokio::task::JoinHandle<()>) {
        let events: Arc<Mutex<Vec<RelayEvent>>> = Arc::default();
        let seen = Arc::clone(&events);
        let notify: Notify = Arc::new(move |e| seen.lock().unwrap().push(e));
        let config = RelayConfig {
            url: format!("ws://{addr}/host"),
            key: key.into(),
        };
        let core = Arc::new(Core::new(CODE.into(), Arc::default()));
        let task = tokio::spawn(run(config, CODE.into(), core, fake, changes, stop, notify));
        (events, task)
    }

    fn start(
        addr: std::net::SocketAddr,
        key: &str,
    ) -> (Arc<Mutex<Vec<RelayEvent>>>, tokio::task::JoinHandle<()>) {
        start_with_changes(addr, key, Arc::new(Fake::default()), None)
    }

    #[tokio::test]
    async fn answers_guests_pushes_state_and_resumes_after_a_cut() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (events, task) = start(addr, KEY);

        let mut relay = accept(&listener).await.unwrap();
        assert_eq!(
            receive(&mut relay).await,
            FromHost::Hello {
                code: CODE.into(),
                resume: None
            }
        );
        emit(&mut relay, &ready(addr, false)).await;
        let join = ToHost::Request {
            rid: 7,
            client: "10.0.0.5".into(),
            path: "/api/join".into(),
            code: Some(CODE.into()),
            body: String::new(),
        };
        emit(&mut relay, &join).await;
        let (mut answered, mut state) = (false, false);
        while !(answered && state) {
            match receive(&mut relay).await {
                FromHost::Response { rid, status, body } => {
                    assert_eq!((rid, status), (7, 200));
                    assert!(body.contains(r#""ok":true"#), "{body}");
                    answered = true;
                }
                FromHost::State { data } => {
                    assert!(data.contains("Titre 7"));
                    state = true;
                }
                other => panic!("unexpected: {other:?}"),
            }
        }

        // Cut: the host comes back with the resume and keeps the same address.
        drop(relay);
        let mut relay = accept(&listener).await.unwrap();
        assert_eq!(
            receive(&mut relay).await,
            FromHost::Hello {
                code: CODE.into(),
                resume: Some(Resume {
                    id: ID.into(),
                    secret: SECRET.into()
                })
            }
        );
        emit(&mut relay, &ready(addr, true)).await;
        // Let the host process `ready`.
        receive(&mut relay).await;
        task.abort();

        let events = events.lock().unwrap().clone();
        assert_eq!(events[0], RelayEvent::Connecting);
        assert!(matches!(
            &events[1],
            RelayEvent::Ready { resumed: false, .. }
        ));
        assert!(events.contains(&RelayEvent::Lost { reason: None }));
        assert!(matches!(
            events.last(),
            Some(RelayEvent::Ready { resumed: true, .. })
        ));
    }

    /// Everything the relay receives until the host leaves.
    async fn last_words(relay: &mut Relay) -> Vec<FromHost> {
        let mut said = Vec::new();
        while let Some(Ok(message)) = relay.next().await {
            if let Message::Text(text) = message {
                said.push(serde_json::from_str(&text).unwrap());
            }
        }
        said
    }

    async fn ends(task: tokio::task::JoinHandle<()>) {
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("the Jam goes on")
            .unwrap();
    }

    #[tokio::test]
    async fn stopped_it_is_closed_on_the_relay() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let (events, task) = start_stoppable(addr, KEY, Arc::default(), None, stopped);
        let mut relay = accept(&listener).await.unwrap();
        receive(&mut relay).await;
        emit(&mut relay, &ready(addr, false)).await;
        // The state: the host is past `ready`.
        receive(&mut relay).await;

        stop.send_replace(true);
        assert_eq!(last_words(&mut relay).await.last(), Some(&FromHost::Close));
        drop(relay);
        ends(task).await;
        assert!(matches!(
            events.lock().unwrap().last(),
            Some(RelayEvent::Ready { .. })
        ));
    }

    /// Stopped during a cut: the Jam waits on the relay, one more connection closes it.
    #[tokio::test]
    async fn stopped_during_a_cut_it_does_not_wait_on_the_relay() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let (events, task) = start_stoppable(addr, KEY, Arc::default(), None, stopped);
        let mut relay = accept(&listener).await.unwrap();
        receive(&mut relay).await;
        emit(&mut relay, &ready(addr, false)).await;
        receive(&mut relay).await;
        drop(relay);
        let lost = RelayEvent::Lost { reason: None };
        while events.lock().unwrap().last() != Some(&lost) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        stop.send_replace(true);
        let mut relay = accept(&listener).await.unwrap();
        assert!(matches!(
            receive(&mut relay).await,
            FromHost::Hello {
                resume: Some(_),
                ..
            }
        ));
        emit(&mut relay, &ready(addr, true)).await;
        // Not the state first: there is no one left to read it.
        assert_eq!(last_words(&mut relay).await, [FromHost::Close]);
        drop(relay);
        ends(task).await;
        assert_eq!(events.lock().unwrap().last(), Some(&lost), "nothing after");
    }

    #[tokio::test]
    async fn stopped_before_the_relay_answered_it_does_not_try_again() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = watch::channel(false);
        let (events, task) = start_stoppable(addr, KEY, Arc::default(), None, stopped);
        let mut relay = accept(&listener).await.unwrap();
        receive(&mut relay).await;
        stop.send_replace(true);
        drop(relay);
        ends(task).await;
        assert_eq!(*events.lock().unwrap(), [RelayEvent::Connecting]);
    }

    #[tokio::test]
    async fn a_refused_key_stops_the_online_jam() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (events, task) = start(listener.local_addr().unwrap(), "mauvaise");
        assert!(accept(&listener).await.is_err());
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .expect("the online Jam should have stopped")
            .unwrap();
        let events = events.lock().unwrap().clone();
        assert!(matches!(events.last(), Some(RelayEvent::Failed { .. })));
    }

    #[tokio::test]
    async fn an_address_outside_the_relay_stops_the_online_jam() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        for (id, url) in [
            (ID, format!("https://other.example/j/{ID}/")),
            ("j1", format!("http://{addr}/j/j1/")),
        ] {
            let (events, task) = start(addr, KEY);
            let mut relay = accept(&listener).await.unwrap();
            receive(&mut relay).await;
            let ready = ToHost::Ready {
                id: id.into(),
                secret: SECRET.into(),
                url,
                resumed: false,
            };
            emit(&mut relay, &ready).await;
            tokio::time::timeout(Duration::from_secs(5), task)
                .await
                .expect("the online Jam should have stopped")
                .unwrap();
            let events = events.lock().unwrap().clone();
            assert!(matches!(events.last(), Some(RelayEvent::Failed { .. })));
            assert!(!events.iter().any(|e| matches!(e, RelayEvent::Ready { .. })));
        }
    }

    #[test]
    fn only_its_own_addresses_are_served_by_a_relay() {
        let config = |url: &str| RelayConfig {
            url: url.into(),
            key: "k".into(),
        };
        let sub = config("wss://jam.example/sub/host");
        assert!(sub.serves("https://jam.example/sub/j/1/", "/j/1/"));
        assert!(sub.serves("https://jam.example:443/sub/j/1/", "/j/1/"));
        for refused in [
            "http://jam.example/sub/j/1/",
            "https://jam.example/j/1/",
            "https://jam.example/sub/j/2/",
            "https://jam.example/sub/j/1",
            "https://jam.example:8443/sub/j/1/",
            "https://jam.example.org/sub/j/1/",
            "https://user@jam.example/sub/j/1/",
            "https://jam.example/sub/j/1/?a=1",
            "https://jam.example/sub/j/1/#code",
            "javascript:alert(1)",
            "",
        ] {
            assert!(!sub.serves(refused, "/j/1/"), "{refused}");
        }
        let local = config("ws://127.0.0.1:8080/host");
        assert!(local.serves("http://127.0.0.1:8080/j/1/", "/j/1/"));
        assert!(!local.serves("https://127.0.0.1:8080/j/1/", "/j/1/"));
    }

    #[tokio::test]
    async fn other_frames_do_not_put_off_the_first_answer() {
        let every = Duration::from_millis(20);
        let pings = futures_util::stream::unfold((), |()| async move {
            tokio::time::sleep(every).await;
            Some((Ok(Message::Ping(Default::default())), ()))
        });
        let started = Instant::now();
        let mut pings = Box::pin(pings);
        assert_eq!(first_text(&mut pings, every * 10).await, None);
        assert!(started.elapsed() < every * 50);

        // A closed connection is reported at once.
        let mut closed = futures_util::stream::iter([Ok(Message::Close(None))])
            .chain(futures_util::stream::pending());
        let answer = tokio::time::timeout(every * 10, first_text(&mut closed, every * 999));
        assert_eq!(answer.await, Ok(None));

        let frames = [
            Message::Pong(Default::default()),
            Message::Text("ok".into()),
        ];
        let mut ready = futures_util::stream::iter(frames.map(Ok));
        let answer = first_text(&mut ready, every).await;
        assert_eq!(answer.as_deref(), Some("ok"));
    }

    #[tokio::test]
    async fn player_change_wakes_relay_push_immediately() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Arc::new(Fake::default());
        let (tx, rx) = watch::channel(0u64);
        let addr = listener.local_addr().unwrap();
        let (_events, task) = start_with_changes(addr, KEY, Arc::clone(&fake), Some(rx));

        let mut relay = accept(&listener).await.unwrap();
        let _ = receive(&mut relay).await;
        emit(&mut relay, &ready(addr, false)).await;
        let FromHost::State { data } = receive(&mut relay).await else {
            panic!("initial state expected");
        };
        assert!(data.contains("\"paused\":false"));

        // Mutate state without notifying `refresh`, then bump `watch`.
        *fake.paused.lock().unwrap() = Some(true);
        tx.send_modify(|v| *v += 1);
        let next = tokio::time::timeout(Duration::from_millis(250), receive(&mut relay))
            .await
            .expect("relay state not pushed immediately on watch change");
        let FromHost::State { data } = next else {
            panic!("state expected, got {next:?}");
        };
        assert!(data.contains("\"paused\":true"));
        task.abort();
    }

    #[test]
    fn protocol_matches_the_relay() {
        // Same messages as relay/src/protocol.rs (the relay's tests).
        let hello = serde_json::to_value(FromHost::Hello {
            code: CODE.into(),
            resume: None,
        })
        .unwrap();
        assert_eq!(
            hello,
            serde_json::json!({"type": "hello", "code": CODE, "resume": null})
        );
        let close = serde_json::to_string(&FromHost::Close).unwrap();
        assert_eq!(close, r#"{"type":"close"}"#);
        let request: ToHost = serde_json::from_str(
            r#"{"type":"request","rid":1,"client":"1.2.3.4","path":"/api/add","code":null,"body":"{}"}"#,
        )
        .unwrap();
        assert!(matches!(request, ToHost::Request { rid: 1, .. }));
    }

    #[test]
    fn relay_refusals_are_translated() {
        // The relay's English (relay/src/host.rs) and an older relay's French: the same.
        for (en, fr) in [
            ("relay full", "relais complet"),
            (
                "too many Jams open from this address",
                "trop de Jams ouvertes depuis cette adresse",
            ),
            (
                "too many Jams created from this address",
                "trop de Jams créées depuis cette adresse",
            ),
        ] {
            assert_eq!(refusal(en), refusal(fr));
            assert!([en, fr].contains(&refusal(en).as_str()));
        }
        assert_eq!(refusal("something new"), "something new");
    }

    /// Jam opened on the real relay (key from `.env`), then called like a guest over
    /// HTTPS through Caddy: `cargo test live_relay -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_relay() {
        let config = RelayConfig::current()
            .expect("relay missing: SEAGLASS_RELAY_KEY and SEAGLASS_RELAY_BASE_URL from .env");
        let events: Arc<Mutex<Vec<RelayEvent>>> = Arc::default();
        let seen = Arc::clone(&events);
        let notify: Notify = Arc::new(move |e| seen.lock().unwrap().push(e));
        let core = Arc::new(Core::new(CODE.into(), Arc::default()));
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(run(
            config,
            CODE.into(),
            core,
            Arc::new(Fake::default()),
            None,
            stopped,
            notify,
        ));
        let url = loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let last = events.lock().unwrap().last().cloned();
            match last {
                Some(RelayEvent::Ready { url, .. }) => break url,
                Some(RelayEvent::Failed { reason }) => panic!("refused: {reason}"),
                _ => {}
            }
        };
        println!("Online Jam: {url}");
        let http = reqwest::Client::new();
        let page = http.get(&url).send().await.unwrap();
        assert_eq!(page.status(), 200);
        assert!(page.text().await.unwrap().contains("jam.js"));

        let post = |call: &str, body: &str| {
            http.post(format!("{url}api/{call}"))
                .header("X-Jam-Code", CODE)
                .header("Content-Type", "application/json")
                .body(body.to_owned())
                .send()
        };
        assert_eq!(post("join", "").await.unwrap().status(), 200);
        let search = post("search", r#"{"query":"x"}"#).await.unwrap();
        assert_eq!(search.status(), 200);
        assert!(search.text().await.unwrap().contains("Titre 2 (Live)"));
        assert_eq!(
            http.post(format!("{url}api/join"))
                .header("X-Jam-Code", "ZZZZZZ")
                .send()
                .await
                .unwrap()
                .status(),
            401
        );

        // State stream through Caddy: the first event must arrive unbuffered.
        let mut events_stream = http
            .get(format!("{url}api/events?code={CODE}"))
            .send()
            .await
            .unwrap();
        assert_eq!(events_stream.status(), 200);
        let mut received = String::new();
        while !received.contains("data: ") {
            let chunk = tokio::time::timeout(Duration::from_secs(10), events_stream.chunk())
                .await
                .expect("no state received through Caddy")
                .unwrap()
                .expect("stream closed");
            received.push_str(&String::from_utf8_lossy(&chunk));
        }
        assert!(received.contains("Titre 7"));

        stop.send_replace(true);
        task.await.unwrap();
        let over = http.get(&url).send().await.unwrap();
        assert_eq!(over.status(), 404, "relay older than 0.2.8?");
        println!("join, search, wrong code, state stream, end: ok");
    }
}
