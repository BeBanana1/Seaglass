//! Connection of a PC (`GET /device`, WebSocket) and calls from its paired phone
//! (`POST /d/<id>`), gitea#430. Bodies are end-to-end encrypted: the relay passes them as is.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};

use tokio::sync::SemaphorePermit;
use tokio::time::Instant;

use crate::devices::{AttachError, Device, is_token};
use crate::jams::{ForwardError, Reply};
use crate::limits::same;
use crate::protocol::{FromDevice, ToDevice};
use crate::{
    BodyError, KEPT_MESSAGE, MAX_DEVICE_BODY, MAX_DEVICE_MESSAGE, READ_BUFFER, Relay,
    content_length, into_text, read_body,
};

const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const PING_INTERVAL: Duration = Duration::from_secs(20);
/// Pause after a large message before its connection closes, if it has a `KEPT_SLOTS` slot: long
/// enough for the batches of a history sync, one call right after the other.
const KEPT_IDLE: Duration = Duration::from_secs(10);

type Sink = SplitSink<WebSocket, Message>;

pub async fn connect(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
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
    let ip = relay.client_ip(peer, &headers);
    if !Relay::allow(&relay.handshakes, ip) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let Ok(pre_hello) = Arc::clone(&relay.pre_hello).try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    upgrade
        .max_message_size(MAX_DEVICE_MESSAGE)
        // A frame is never larger than a message (default 16 MiB, #270).
        .max_frame_size(MAX_DEVICE_MESSAGE)
        .read_buffer_size(READ_BUFFER)
        .on_upgrade(move |socket| session(socket, relay, ip, pre_hello))
}

async fn session(
    socket: WebSocket,
    relay: Arc<Relay>,
    ip: IpAddr,
    pre_hello: tokio::sync::OwnedSemaphorePermit,
) {
    let (mut sink, mut stream) = socket.split();
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, stream.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<FromDevice>(&text).ok(),
        _ => None,
    };
    drop(pre_hello);
    let Some(FromDevice::Hello { id, secret }) = hello else {
        return;
    };
    let refuse = |message: &str| ToDevice::Error {
        message: message.to_owned(),
    };
    if !is_token(&id) || !is_token(&secret) {
        let _ = send(&mut sink, refuse("invalid identifier")).await;
        return;
    }
    let attached = relay.devices.attach(
        &id,
        &secret,
        ip,
        relay.config.max_devices,
        relay.config.max_devices_per_address,
    );
    let (device, mut outbox, generation) = match attached {
        Ok(attached) => attached,
        Err(e) => {
            let message = match e {
                AttachError::Taken => "identifier already in use",
                AttachError::Full => "relay full",
                AttachError::TooManyForAddress => "too many devices from this address",
            };
            let _ = send(&mut sink, refuse(message)).await;
            return;
        }
    };
    tracing::info!(
        "Device {} connected ({} in all)",
        short(&id),
        relay.devices.len()
    );
    let ready = ToDevice::Ready {
        url: format!("{}/d/{id}", relay.config.public_url),
    };
    if send(&mut sink, ready).await.is_some() {
        run(&relay, &mut sink, &mut stream, &mut outbox, &device).await;
    }
    relay.devices.detach(&id, generation);
    tracing::info!("Device {} disconnected", short(&id));
}

/// Control frames a PC may have sent since it connected `open` ago. The app sends 1 every 20 s, its
/// answer to the relay's ping (2 up to 0.7.0, with a ping of its own), which pile up unread while
/// nothing is awaited: the allowance follows the age of the connection, at twice the pace of the
/// older versions, so that a tunnel idle for days is not cut on its first call.
fn control_frames_allowed(open: Duration) -> u64 {
    64 + open.as_secs() / 5
}

/// What a connection keeps in memory once a large message went through (`KEPT_MESSAGE`), and
/// when it is closed to give it back.
#[derive(Default)]
struct Kept<'a> {
    /// One of the relay's `KEPT_SLOTS`: the connection may stay open between two calls.
    slot: Option<SemaphorePermit<'a>>,
    close_at: Option<Instant>,
}

impl<'a> Kept<'a> {
    /// A message of `length` bytes went through, in either direction.
    fn carried(&mut self, relay: &'a Relay, length: usize) {
        // Once it is ending, nothing puts that off.
        if length <= KEPT_MESSAGE || self.ending() {
            return;
        }
        if self.slot.is_none() {
            self.slot = relay.device_kept.try_acquire().ok();
        }
        let pause = if self.slot.is_some() {
            KEPT_IDLE
        } else {
            relay.config.device_timeout
        };
        self.close_at = Some(Instant::now() + pause);
    }

    /// Without a slot, the connection takes no new call after a large message (`offline`, as once it
    /// is closed), and only lives until the calls it already sent are answered (#457): another one
    /// may be on its way with the large one.
    fn ending(&self) -> bool {
        self.close_at.is_some() && self.slot.is_none()
    }

    /// When to close, if that does not cut a call in progress. Without a slot, it may.
    fn deadline(&self, waiting: bool) -> Option<Instant> {
        self.close_at.filter(|_| self.slot.is_none() || !waiting)
    }
}

/// Serves a PC's connection. It is **only read while its phone awaits an answer**, and with
/// one of the relay's read slots (`Relay::device_reads`): a PC cannot make the relay hold
/// messages nobody asked for, and all PCs together never have more than `DEVICE_READ_SLOTS`
/// messages of `MAX_DEVICE_MESSAGE` in memory. What a PC sends meanwhile waits in the
/// system's socket buffer, which is bounded.
///
/// A slot is kept from the start of a read until the next complete `Text`: a message cut
/// halfway stays buffered in the WebSocket, so the only way to give its memory back is to
/// close. Hence, with a slot held, the connection closes when the last waiter leaves, or
/// `Config::device_timeout` after the read started. Control frames neither release the slot nor
/// put that off, and are counted (`control_frames_allowed`). The PC reconnects within 1 s.
///
/// The WebSocket also keeps the capacity of its largest message, in each direction: after a
/// large one, see `Kept`.
///
/// When nothing is awaited, the connection is not read: a dead PC is only noticed when a ping
/// can no longer be written, or replaced when it comes back.
async fn run(
    relay: &Relay,
    sink: &mut Sink,
    stream: &mut SplitStream<WebSocket>,
    outbox: &mut tokio::sync::mpsc::Receiver<ToDevice>,
    device: &Device,
) {
    let opened = Instant::now();
    let mut ping = crate::pings(PING_INTERVAL);
    let mut slot = None;
    // Calls sent to the PC, those still awaited at least: the others may be waiting in `outbox`.
    let mut sent = Vec::new();
    let mut reading_since = opened;
    let mut control_frames = 0u64;
    let mut kept = Kept::default();
    loop {
        // Before the check: a waiter leaving in between still wakes this turn. No `enable()`: tokio
        // guarantees `notify_waiters()` to a `Notified` that exists, even not polled yet.
        let cleared = device.waiters_cleared().notified();
        let ending = kept.ending();
        if ending {
            // The calls still in the queue will not go out, and the next ones find it closed. Only
            // those sent are left to wait for: once their phones are gone, `cleared` tells.
            outbox.close();
            while outbox.try_recv().is_ok() {}
            device.fail_others(&sent);
        }
        let waiting = device.awaits_answer();
        if (slot.is_some() || ending) && !waiting {
            return;
        }
        let close_at = kept.deadline(waiting);
        tokio::select! {
            acquired = relay.device_reads.acquire(), if waiting && slot.is_none() => {
                // Nothing read yet: if the last waiter has just left, nothing to give back.
                if device.awaits_answer() {
                    slot = acquired.ok();
                    reading_since = Instant::now();
                }
            }
            () = cleared, if waiting => {}
            () = tokio::time::sleep_until(reading_since + relay.config.device_timeout),
                if slot.is_some() => return,
            () = tokio::time::sleep_until(close_at.unwrap_or(opened)), if close_at.is_some() => {
                return;
            }
            incoming = stream.next(), if slot.is_some() => {
                let Some(Ok(message)) = incoming else { return };
                match message {
                    Message::Text(text) => {
                        slot = None;
                        kept.carried(relay, text.len());
                        if let Ok(FromDevice::Response { rid, status, body }) =
                            serde_json::from_str::<FromDevice>(&text)
                        {
                            drop(text);
                            device.respond(rid, Reply { status, body });
                        }
                    }
                    Message::Ping(_) | Message::Pong(_) => {
                        control_frames += 1;
                        if control_frames > control_frames_allowed(opened.elapsed()) {
                            return;
                        }
                    }
                    // The protocol only has `Text` messages.
                    Message::Binary(_) | Message::Close(_) => return,
                }
            }
            outgoing = outbox.recv(), if !ending => {
                let Some(message) = outgoing else { return };
                if let ToDevice::Request { rid, .. } = &message {
                    device.keep_awaited(&mut sent);
                    sent.push(*rid);
                }
                let Some(length) = send(sink, message).await else { return };
                kept.carried(relay, length);
            }
            () = device.replaced.notified() => return,
            _ = ping.tick() => {
                let ping = sink.send(Message::Ping(Default::default()));
                if !matches!(tokio::time::timeout(PING_INTERVAL, ping).await, Ok(Ok(()))) {
                    return;
                }
            }
        }
    }
}

/// Sends `message`; returns its length, `None` if the connection is lost. Takes the message:
/// its body must not stay in memory next to its JSON form during the send.
async fn send(sink: &mut Sink, message: ToDevice) -> Option<usize> {
    let text = serde_json::to_string(&message).ok()?;
    drop(message);
    let length = text.len();
    let sent = sink.send(Message::Text(text.into()));
    match tokio::time::timeout(Duration::from_secs(30), sent).await {
        Ok(Ok(())) => Some(length),
        _ => None,
    }
}

fn reply(status: StatusCode, body: String) -> Response {
    let mut response = (status, body).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn error(status: StatusCode, kind: &str) -> Response {
    let mut response = (status, serde_json::json!({ "error": kind }).to_string()).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

/// A packet is base64 (`handoff::sealed` in the app). Refusing what JSON would escape keeps the
/// message to the PC as long as the packet, as the memory budget assumes (`DEVICE_READ_SLOTS`).
fn is_packet(body: &str) -> bool {
    body.bytes()
        .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\')
}

/// KiB of `Relay::device_uploads` a packet reserves from its declared length.
fn reservation(length: usize) -> u32 {
    let bytes = length.min(MAX_DEVICE_BODY);
    u32::try_from(bytes.div_ceil(1024).max(1)).unwrap_or(u32::MAX)
}

/// Call from the phone: encrypted packet forwarded to the PC, its answer sent back as is.
/// 404 `offline`: the PC is not connected. The body is only read once the rate limit, the
/// device and the memory budget have let the call through.
pub async fn call(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let ip = relay.client_ip(peer, &headers);
    if !Relay::allow(&relay.device_calls, ip) {
        return error(StatusCode::TOO_MANY_REQUESTS, "slow");
    }
    let Some(device) = relay.devices.get(&id) else {
        return error(StatusCode::NOT_FOUND, "offline");
    };
    let Some(length) = content_length(&headers) else {
        return error(StatusCode::LENGTH_REQUIRED, "length");
    };
    if length > MAX_DEVICE_BODY {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
    }
    let kib = reservation(length);
    // Held until the answer: the packet stays in memory while the PC handles it.
    let Ok(_device_reserved) = device.try_reserve(kib) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "busy");
    };
    let Ok(_reserved) = relay.device_uploads.try_acquire_many(kib) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "busy");
    };
    let body = match read_body(body, &headers, MAX_DEVICE_BODY).await {
        Ok(body) => body,
        Err(BodyError::TooLarge) => return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
        Err(BodyError::Timeout) => return error(StatusCode::REQUEST_TIMEOUT, "timeout"),
    };
    let Some(body) = into_text(body).filter(|body| is_packet(body)) else {
        return error(StatusCode::BAD_REQUEST, "body");
    };
    // Not held while the PC answers.
    drop(headers);
    match device.forward(ip, body, relay.config.device_timeout).await {
        Ok(answer) => reply(
            StatusCode::from_u16(answer.status).unwrap_or(StatusCode::BAD_GATEWAY),
            answer.body,
        ),
        Err(ForwardError::Offline) => error(StatusCode::NOT_FOUND, "offline"),
        Err(ForwardError::Busy) => error(StatusCode::SERVICE_UNAVAILABLE, "busy"),
    }
}

fn short(id: &str) -> &str {
    id.get(..6).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_reserve_their_declared_size() {
        assert_eq!(reservation(0), 1);
        assert_eq!(reservation(1025), 2);
        assert_eq!(reservation(999_999_999), 8 * 1024);
    }

    #[test]
    fn a_packet_is_never_longer_once_in_json() {
        let packet = "abcXYZ019+/=";
        assert!(is_packet(packet));
        assert_eq!(
            serde_json::to_string(packet).unwrap().len(),
            packet.len() + 2
        );
        for refused in ["a\u{1}", "a\n", "a b", "a\"", "a\\", "é"] {
            assert!(!is_packet(refused), "{refused:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn few_connections_stay_open_after_a_large_message() {
        let relay = Relay::new(crate::Config::new("https://jam.example", "k"));
        let timeout = relay.config.device_timeout;
        let mut kept: Vec<_> = (0..=crate::KEPT_SLOTS).map(|_| Kept::default()).collect();
        for kept in &mut kept {
            kept.carried(&relay, KEPT_MESSAGE);
            assert!(!kept.ending());
            assert_eq!(kept.deadline(false), None);
            kept.carried(&relay, KEPT_MESSAGE + 1);
        }
        let last = kept.pop().unwrap();
        // With a slot: closed once idle, never during a call.
        for kept in &kept {
            assert!(!kept.ending());
            assert_eq!(kept.deadline(true), None);
            assert_eq!(kept.deadline(false), Some(Instant::now() + KEPT_IDLE));
        }
        // Without one: closed with the answer, or when it is too late for one.
        assert!(last.ending());
        assert_eq!(last.deadline(true), Some(Instant::now() + timeout));
        // A closed connection gives its slot back.
        kept.pop();
        let mut next = Kept::default();
        next.carried(&relay, KEPT_MESSAGE + 1);
        assert!(!next.ending());
    }

    #[test]
    fn an_idle_tunnel_never_runs_out_of_control_frames() {
        // The app: 2 frames every 20 s, all read at once on the first call after a while.
        for hours in [0, 1, 24, 24 * 30] {
            let open = Duration::from_secs(hours * 3600);
            assert!(
                control_frames_allowed(open) > open.as_secs() / 10,
                "{hours} h"
            );
        }
        assert_eq!(control_frames_allowed(Duration::ZERO), 64);
    }
}
