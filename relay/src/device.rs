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

use crate::devices::{AttachError, DEVICE_TIMEOUT, Device, is_token};
use crate::jams::{ForwardError, Reply};
use crate::limits::same;
use crate::protocol::{FromDevice, ToDevice};
use crate::{
    BodyError, MAX_DEVICE_BODY, MAX_DEVICE_MESSAGE, Relay, content_length, into_text, read_body,
};

const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const PING_INTERVAL: Duration = Duration::from_secs(20);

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
        let _ = send(&mut sink, &refuse("invalid identifier")).await;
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
            let _ = send(&mut sink, &refuse(message)).await;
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
    if send(&mut sink, &ready).await {
        run(&relay, &mut sink, &mut stream, &mut outbox, &device).await;
    }
    relay.devices.detach(&id, generation);
    tracing::info!("Device {} disconnected", short(&id));
}

/// Serves a PC's connection. It is **only read while its phone awaits an answer**, and with
/// one of the relay's read slots (`Relay::device_reads`): a PC cannot make the relay hold
/// messages nobody asked for, and all PCs together never have more than `DEVICE_READ_SLOTS`
/// messages of `MAX_DEVICE_MESSAGE` in memory. What a PC sends meanwhile waits in the
/// system's socket buffer, which is bounded.
///
/// A slot is kept from the start of a read until the next complete message (a message cut
/// halfway would otherwise stay buffered without one), or released if all pending requests
/// clear (`waiters_cleared`). Holding a slot for `DEVICE_TIMEOUT` without a complete
/// message closes the connection. When nothing is awaited, the connection is not read: a
/// dead PC is only noticed when a ping can no longer be written, or replaced when it comes back.
async fn run(
    relay: &Relay,
    sink: &mut Sink,
    stream: &mut SplitStream<WebSocket>,
    outbox: &mut tokio::sync::mpsc::Receiver<ToDevice>,
    device: &Device,
) {
    let mut ping = tokio::time::interval(PING_INTERVAL);
    let mut slot = None;
    let mut reading_since = tokio::time::Instant::now();
    loop {
        let waiting = device.awaits_answer();
        if slot.is_some() && !waiting {
            slot = None;
        }
        tokio::select! {
            acquired = relay.device_reads.acquire(), if waiting && slot.is_none() => {
                slot = acquired.ok();
                reading_since = tokio::time::Instant::now();
            }
            () = device.waiters_cleared().notified(), if slot.is_some() => {
                if !device.awaits_answer() {
                    slot = None;
                }
            }
            () = tokio::time::sleep_until(reading_since + DEVICE_TIMEOUT), if slot.is_some() => {
                return;
            }
            incoming = stream.next(), if slot.is_some() => {
                slot = None;
                let Some(Ok(message)) = incoming else { return };
                match message {
                    Message::Text(text) => {
                        if let Ok(FromDevice::Response { rid, status, body }) =
                            serde_json::from_str::<FromDevice>(&text)
                        {
                            device.respond(rid, Reply { status, body });
                        }
                    }
                    Message::Close(_) => return,
                    _ => {}
                }
            }
            outgoing = outbox.recv() => {
                let Some(message) = outgoing else { return };
                if !send(sink, &message).await {
                    return;
                }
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

async fn send(sink: &mut Sink, message: &ToDevice) -> bool {
    let Ok(text) = serde_json::to_string(message) else {
        return false;
    };
    matches!(
        tokio::time::timeout(
            Duration::from_secs(30),
            sink.send(Message::Text(text.into()))
        )
        .await,
        Ok(Ok(()))
    )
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
    let Some(body) = into_text(body) else {
        return error(StatusCode::BAD_REQUEST, "body");
    };
    match device.forward(ip, body).await {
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
}
