//! Connection of the host's app (`GET /host`, WebSocket).

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};

use crate::io::Peer;
use crate::jams::{CreateError, Jam, Reply};
use crate::limits::same;
use crate::pool::Taken;
use crate::protocol::{FromHost, Resume, ToHost};
use crate::{MAX_HELLO, MAX_HOST_MESSAGE, PRE_HELLO, READ_BUFFER, Relay};

/// The host must say `hello` within this delay.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Ping sent to the host; with no message from it for `IDLE_TIMEOUT`, the
/// connection is considered lost (the Jam waits for its resume).
const PING_INTERVAL: Duration = Duration::from_secs(20);
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

pub async fn connect(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(peer): ConnectInfo<Peer>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let key = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    if !same(key, &relay.config.host_key) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let ip = relay.client_ip(&peer, &headers);
    if !Relay::allow(&relay.handshakes, ip) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let Some(pre_hello) = relay.pre_hello.take(ip, 1, PRE_HELLO) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    peer.limit(MAX_HELLO);
    upgrade
        .max_message_size(MAX_HOST_MESSAGE)
        // A frame is never larger than a message (default 16 MiB, #270).
        .max_frame_size(MAX_HOST_MESSAGE)
        .read_buffer_size(READ_BUFFER)
        .on_upgrade(move |socket| session(socket, relay, ip, peer, pre_hello))
}

/// Access code of a Jam: 1 to 32 ASCII letters and digits (6 in the app).
fn is_code(code: &str) -> bool {
    (1..=32).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn refusal(e: CreateError) -> &'static str {
    match e {
        CreateError::Full => "relay full",
        CreateError::TooManyForAddress => "too many Jams open from this address",
    }
}

async fn session(
    socket: WebSocket,
    relay: Arc<Relay>,
    ip: std::net::IpAddr,
    peer: Peer,
    pre_hello: Taken,
) {
    let (mut sink, mut stream) = socket.split();
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, stream.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<FromHost>(&text).ok(),
        _ => None,
    };
    drop(pre_hello);
    peer.unlimit();
    let Some(FromHost::Hello { code, resume }) = hello else {
        return;
    };
    let Opened {
        jam,
        mut outbox,
        generation,
        resumed,
    } = match open(&relay, &code, resume, ip) {
        Ok(opened) => opened,
        Err(message) => {
            let message = message.to_owned();
            let _ = send(&mut sink, &ToHost::Error { message }).await;
            return;
        }
    };
    tracing::info!(
        "Jam {}: host {} ({} open)",
        short(&jam.id),
        if resumed { "resumed" } else { "connected" },
        relay.jams.len()
    );
    let ready = ToHost::Ready {
        id: jam.id.clone(),
        secret: jam.secret().to_owned(),
        url: format!("{}/j/{}/", relay.config.public_url, jam.id),
        resumed,
    };
    let end = if send(&mut sink, &ready).await {
        run(&mut sink, &mut stream, &mut outbox, &jam).await
    } else {
        End::Lost
    };
    if end == End::ByHost {
        relay.jams.end(&jam, generation);
        tracing::info!("Jam {}: ended by its host", short(&jam.id));
    } else {
        jam.detach(generation);
        tracing::info!("Jam {}: host disconnected", short(&jam.id));
    }
}

/// A host's Jam, with its connection attached.
struct Opened {
    jam: Arc<Jam>,
    outbox: tokio::sync::mpsc::Receiver<ToHost>,
    /// `Jam::attach`'s number of this connection.
    generation: u64,
    resumed: bool,
}

/// The Jam to resume, otherwise a new one: a Jam that expires while it is resumed is one that is
/// not there anymore. A resume refused by the per-address limit does not open a new Jam: the host
/// tries again, and keeps its address and its QR code.
fn open(
    relay: &Relay,
    code: &str,
    resume: Option<Resume>,
    ip: std::net::IpAddr,
) -> Result<Opened, &'static str> {
    if !is_code(code) {
        return Err("invalid code");
    }
    let per_address = relay.config.max_jams_per_address;
    if let Some(Resume { id, secret }) = resume
        && let Some(jam) = relay
            .jams
            .resume(&id, &secret, ip, per_address)
            .map_err(refusal)?
        && let Some((outbox, generation)) = jam.attach(code.to_owned(), ip)
    {
        return Ok(Opened {
            jam,
            outbox,
            generation,
            resumed: true,
        });
    }
    if !Relay::allow(&relay.creations, ip) {
        return Err("too many Jams created from this address");
    }
    let jam = relay
        .jams
        .create(code.to_owned(), ip, relay.config.max_jams, per_address)
        .map_err(refusal)?;
    // Just created: nothing has closed it.
    let (outbox, generation) = jam.attach(code.to_owned(), ip).ok_or("Jam expired")?;
    Ok(Opened {
        jam,
        outbox,
        generation,
        resumed: false,
    })
}

/// How a host connection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// Cut: the Jam waits for its host to resume it.
    Lost,
    /// The host ended the Jam.
    ByHost,
}

/// Relays both ways until the connection ends.
async fn run(
    sink: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    stream: &mut futures_util::stream::SplitStream<WebSocket>,
    outbox: &mut tokio::sync::mpsc::Receiver<ToHost>,
    jam: &Jam,
) -> End {
    let mut ping = crate::pings(PING_INTERVAL);
    let mut last_seen = tokio::time::Instant::now();
    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { return End::Lost };
                last_seen = tokio::time::Instant::now();
                match message {
                    Message::Text(text) => match serde_json::from_str::<FromHost>(&text) {
                        Ok(FromHost::Close) => return End::ByHost,
                        Ok(message) => handle(jam, message),
                        // From a newer app: ignored.
                        Err(_) => {}
                    },
                    Message::Close(_) => return End::Lost,
                    _ => {}
                }
            }
            outgoing = outbox.recv() => {
                let Some(message) = outgoing else { return End::Lost };
                let closing = matches!(message, ToHost::Error { .. });
                if !send(sink, &message).await || closing {
                    return End::Lost;
                }
            }
            _ = ping.tick() => {
                if last_seen.elapsed() >= IDLE_TIMEOUT {
                    return End::Lost;
                }
                // Bounded like the device's (#270): a host that stops reading would hold the
                // session, its Jam and its slot until TCP gives up.
                let ping = sink.send(Message::Ping(Default::default()));
                if !matches!(tokio::time::timeout(PING_INTERVAL, ping).await, Ok(Ok(()))) {
                    return End::Lost;
                }
            }
        }
    }
}

fn handle(jam: &Jam, message: FromHost) {
    match message {
        FromHost::Response { rid, status, body } => jam.respond(rid, Reply { status, body }),
        FromHost::State { data } => jam.push_state(&data),
        // A second `hello` is ignored; `close` ends the connection (`run`).
        FromHost::Hello { .. } | FromHost::Close => {}
    }
}

async fn send(
    sink: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    message: &ToHost,
) -> bool {
    let Ok(text) = serde_json::to_string(message) else {
        return false;
    };
    matches!(
        tokio::time::timeout(
            Duration::from_secs(10),
            sink.send(Message::Text(text.into()))
        )
        .await,
        Ok(Ok(()))
    )
}

/// Start of the identifier, for the logs (the full identifier gives access to the page).
fn short(id: &str) -> &str {
    id.get(..6).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::is_code;

    #[test]
    fn codes_are_short_and_plain() {
        assert!(is_code("AB23CD"));
        assert!(is_code(&"A".repeat(32)));
        for refused in ["", "AB 23", "AB-23", "é", &"A".repeat(33)] {
            assert!(!is_code(refused), "{refused:?}");
        }
    }
}
