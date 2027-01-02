//! Seaglass Jam relay (gitea#25, step 3a): makes a Jam reachable from the Internet, with no
//! shared Wi-Fi and no open port at the host's.
//!
//! The host's app connects over WebSocket (`/host`); guests open `/j/<id>/` (page served
//! here, the same as the local Jam) and their API calls are forwarded to the host, the only
//! one talking to TIDAL and the player. The relay only sees titles, first names and the
//! Jam code; never a TIDAL token nor an audio stream.
//!
//! It also links a PC to its paired phone (gitea#430, `/device` and `/d/<id>`): playback handoff
//! and listening history, end-to-end encrypted, unreadable here.
//!
//! **Request bodies** are read by the handlers themselves (`read_body`), only once the
//! rate limit and the target (Jam, device) have been checked: an `axum` body extractor
//! would buffer the whole body before any check, and the container only has 128 MiB.
//!
//! **Request heads** (address and headers) are bounded too, by `limit_head`: the HTTP server
//! accepts up to about 400 KiB of them, and holds them as long as the call.

mod device;
pub mod devices;
mod guest;
mod host;
mod io;
pub mod jams;
pub mod limits;
pub mod pool;
pub mod protocol;

use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::StreamExt;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use devices::Devices;
pub use io::listen;
use io::{Listener, Peer};
use jams::Registry;
use limits::Rate;
use pool::{Caps, Pool};

/// What `GET /version` answers (#217): the crate version, then the commit the image was built
/// from (`RELAY_GIT_SHA` build argument, `unknown` outside the Dockerfile), so whether a
/// deploy carries a fix can be checked from outside. `/healthz` stays `ok`: the app compares
/// it to exactly that when a relay is chosen (gitea#452).
pub fn version() -> String {
    format!(
        "seaglass-relay {} {}",
        env!("CARGO_PKG_VERSION"),
        option_env!("RELAY_GIT_SHA")
            .filter(|sha| !sha.is_empty())
            .unwrap_or("unknown")
    )
}

/// Address and headers of a request, all together. A browser sends about 1 KiB; the rest is
/// room for the cookies of a parent domain.
const MAX_HEAD: usize = 16 * 1024;
/// Body of a guest request (like the local Jam).
const MAX_BODY: usize = 2 * 1024;
/// Message from the host (state of 20 tracks, answer with 30 results).
const MAX_HOST_MESSAGE: usize = 256 * 1024;
/// State of a Jam's guests (`FromHost::State`), a fraction of a message: every open page may hold
/// one. 20 tracks are about 10 to 20 KiB.
const MAX_STATE: usize = 64 * 1024;
/// First message of a host or a PC (`Hello`, under 1 KiB), which anyone with the build key sends
/// before any other check. Without it, each could be as long as the next ones, up to 4 MiB.
const MAX_HELLO: usize = 32 * 1024;
/// Encrypted packet from the phone to its PC. The app sends 4 MiB at most (`MAX_LARGE_BODY`), 5.4
/// once sealed and in base64. The PC's app closes its tunnel on a message over 8 MiB, JSON envelope
/// included: up to 0.2.10, a packet of exactly 8 MiB cut it.
const MAX_DEVICE_BODY: usize = 6 * 1024 * 1024;
/// Message from a PC (encrypted answer, JSON envelope included). Largest measured on
/// 2026-11-25: about 2.4 MiB, a handoff at the limits the phone accepts (20,000 tracks in
/// the context, 2,000 in the manual queue); a full history batch is about 2 MiB.
const MAX_DEVICE_MESSAGE: usize = 4 * 1024 * 1024;
/// Phone packets held in memory at the same time, in bytes, per phone address and all together. A
/// packet counts as it arrives (a `Content-Length` alone takes nothing) and until it is sent to the
/// PC or its phone gives up. Beyond, `503 busy`, which the phone treats as an unreachable PC
/// (history sync tries again later, a handoff can be retried).
const UPLOADS: Caps = Caps {
    total: 2 * MAX_DEVICE_BODY,
    per_address: MAX_DEVICE_BODY,
};
/// The same for one device, whatever the addresses that call it.
const DEVICE_UPLOADS: Caps = Caps {
    total: MAX_DEVICE_BODY,
    per_address: MAX_DEVICE_BODY,
};
/// Answers of the PCs on their way to the phones, in bytes, per phone address and all together:
/// a phone that asks and does not read would otherwise pile them up. `503 busy` beyond.
const DEVICE_ANSWERS: Caps = Caps {
    total: 12 * 1024 * 1024,
    per_address: 6 * 1024 * 1024,
};
/// The same for the answers of the hosts to their guests (30 results are about 10 KiB).
const GUEST_ANSWERS: Caps = Caps {
    total: 4 * 1024 * 1024,
    per_address: 1024 * 1024,
};
/// State streams open at the same time, all Jams together (`Config::max_streams` for each Jam).
/// Each one holds one state at most (`MAX_STATE`).
const STREAMS: Caps = Caps {
    total: 192,
    per_address: 48,
};
/// PC connections read at the same time (`device::run`): a PC is only read while its phone
/// awaits an answer to a call it has received, and with one of these slots, released after each
/// message. One per address (`Device::reads`).
///
/// **Memory budget** (container: 128 MiB), everything full at once: uploads are held twice while
/// forwarded (body, then the message to the PC), 2 × 12 MiB; a message read is held twice while
/// parsed (frame, then the answer's body), 4 slots × 2 × 4 MiB; answers being sent, 12 + 4 MiB;
/// what idle connections keep, 2 `KEPT_SLOTS` × (6 + 4 MiB) and 200 × 2 `KEPT_MESSAGE`, about
/// 33 MiB; 192 state streams, 12 MiB if each holds a different state; 20 Jams with 256 KiB host
/// messages, about 10 MiB; the process itself, about 5 MiB. About 130 MiB, which takes dozens of
/// addresses acting together. Measured on 2027-01-02, from a single one: 21 MiB at most
/// (`docs/jam.md`, 0.2.11).
/// Guest calls come on top: about 35 KiB each while the host has not answered, so about 4 MiB
/// for a Jam with its 128 calls waiting (measured on 2026-12-29). Before `MAX_HEAD`, heads of
/// 370 KiB made it 93 MiB.
const DEVICE_READ_SLOTS: usize = 4;
/// A WebSocket keeps the capacity of its largest message, in each direction, until it closes
/// (tungstenite reuses its buffers). Past this length, the connection takes one of the
/// `KEPT_SLOTS` and closes once idle; without one, it closes with the answers to the calls it
/// already sent (`device::Kept`).
const KEPT_MESSAGE: usize = 32 * 1024;
const KEPT_SLOTS: usize = 2;
/// Longest a connection keeps one of them: calls that follow one another without a pause would
/// otherwise never let it go.
const KEPT_MAX: Duration = Duration::from_secs(120);
/// Read buffer of a WebSocket, allocated with it (128 KiB by default: 28 MiB for 220 idle
/// connections).
const READ_BUFFER: usize = 16 * 1024;

/// Ticks for a WebSocket's pings, the first one after `period`: the connection has just proved
/// itself. A tick that comes late (computer asleep, long send) pushes back the next ones instead of
/// being followed by all those missed.
fn pings(period: Duration) -> tokio::time::Interval {
    let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticks
}
/// Concurrent WebSocket upgrades waiting for their initial `Hello` frame.
const PRE_HELLO: Caps = Caps {
    total: 32,
    per_address: 4,
};
/// WebSocket upgrades per address per minute.
const HANDSHAKES_PER_MINUTE: usize = 30;
const BODY_READ_BASE: Duration = Duration::from_secs(5);
const BODY_READ_MAX: Duration = Duration::from_secs(20);
const BODY_READ_SLICE: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub struct Config {
    /// Public address without a trailing `/`, for example `https://jam.example.org`.
    pub public_url: String,
    /// Build key of the app (`SEAGLASS_RELAY_KEY`): keeps robots out, not a secret.
    pub host_key: String,
    pub max_jams: usize,
    /// Jams open at the same time for one host address (gitea#257): the build key can be read
    /// in the app, a single address must not be able to fill the relay.
    pub max_jams_per_address: usize,
    /// Lifetime of a Jam, resumes included.
    pub lifetime: Duration,
    /// Time left to the host to come back after a cut (mobile network).
    pub grace: Duration,
    /// Client address read from `X-Forwarded-For` (behind Caddy only).
    pub trust_proxy: bool,
    /// Jams created per address and per hour.
    pub creations_per_hour: usize,
    /// API calls per address and per minute (all Jams together). Generous: on mobile data,
    /// several guests go out through the same address and search while typing (gitea#256); the
    /// host then counts per guest.
    pub requests_per_minute: usize,
    /// Pages open per Jam.
    pub max_streams: usize,
    /// Of which from the same address: guests on the same Wi-Fi share one.
    pub max_streams_per_address: usize,
    /// A connection whose client takes nothing of what is sent to it for this long is cut.
    pub write_stall: Duration,
    /// PCs connected at the same time (gitea#430).
    pub max_devices: usize,
    /// Of which from the same address.
    pub max_devices_per_address: usize,
    /// Phone calls per address and per minute.
    pub device_calls_per_minute: usize,
    /// Longest wait for a PC's answer (shorter in the tests).
    pub device_timeout: Duration,
}

impl Config {
    pub fn new(public_url: &str, host_key: &str) -> Self {
        Self {
            public_url: public_url.trim_end_matches('/').to_owned(),
            host_key: host_key.to_owned(),
            max_jams: 20,
            max_jams_per_address: 3,
            lifetime: Duration::from_secs(12 * 3600),
            grace: Duration::from_secs(30 * 60),
            trust_proxy: false,
            creations_per_hour: 10,
            requests_per_minute: 300,
            max_streams: 64,
            max_streams_per_address: 32,
            write_stall: Duration::from_secs(20),
            max_devices: 200,
            max_devices_per_address: 3,
            device_calls_per_minute: 120,
            device_timeout: devices::DEVICE_TIMEOUT,
        }
    }
}

pub(crate) struct Relay {
    config: Config,
    jams: Registry,
    devices: Devices,
    creations: Mutex<Rate>,
    requests: Mutex<Rate>,
    device_calls: Mutex<Rate>,
    handshakes: Mutex<Rate>,
    /// Phone packets in memory (`UPLOADS`).
    device_uploads: Arc<Pool>,
    /// Answers being sent to the phones (`DEVICE_ANSWERS`) and to the guests (`GUEST_ANSWERS`).
    device_answers: Arc<Pool>,
    guest_answers: Arc<Pool>,
    /// State streams open (`STREAMS`).
    streams: Arc<Pool>,
    /// PC connections that may be read now (`DEVICE_READ_SLOTS`).
    device_reads: Semaphore,
    /// PC connections that may stay open after a large message (`KEPT_SLOTS`).
    device_kept: Semaphore,
    /// Concurrent WebSocket connections awaiting `Hello` (`PRE_HELLO`).
    pre_hello: Arc<Pool>,
}

impl Relay {
    fn new(config: Config) -> Self {
        let minute = Duration::from_secs(60);
        let rate = |max, window| Mutex::new(Rate::new(max, window));
        Self {
            creations: rate(config.creations_per_hour, 60 * minute),
            requests: rate(config.requests_per_minute, minute),
            device_calls: rate(config.device_calls_per_minute, minute),
            handshakes: rate(HANDSHAKES_PER_MINUTE, minute),
            device_uploads: Arc::default(),
            device_answers: Arc::default(),
            guest_answers: Arc::default(),
            streams: Arc::default(),
            device_reads: Semaphore::new(DEVICE_READ_SLOTS),
            device_kept: Semaphore::new(KEPT_SLOTS),
            pre_hello: Arc::default(),
            jams: Registry::default(),
            devices: Devices::default(),
            config,
        }
    }

    /// Address counted by every limit and passed to the host: see `limits::network`.
    fn client_ip(&self, peer: &Peer, headers: &HeaderMap) -> IpAddr {
        let forwarded = self
            .config
            .trust_proxy
            .then(|| {
                headers
                    .get_all("x-forwarded-for")
                    .iter()
                    .next_back()
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.rsplit(',').next())
                    .and_then(|v| v.trim().parse().ok())
            })
            .flatten();
        limits::network(forwarded.unwrap_or(peer.addr.ip()))
    }

    fn allow(rate: &Mutex<Rate>, ip: IpAddr) -> bool {
        rate.lock()
            .unwrap_or_else(|e| e.into_inner())
            .allow(ip, Instant::now())
    }
}

/// Length of a request's address and headers, separators left out. The address may be in
/// absolute form (`GET http://host/path`), its host then counts too.
fn head_length(request: &Request) -> usize {
    let uri = request.uri();
    let host = uri.authority().map_or(0, |a| a.as_str().len());
    let target = uri.path_and_query().map_or(0, |t| t.as_str().len());
    let headers = request.headers().iter();
    let headers: usize = headers.map(|(k, v)| k.as_str().len() + v.len()).sum();
    uri.scheme_str().map_or(0, str::len) + host + target + headers
}

/// Refuses a request whose head is over `MAX_HEAD`, before any handler. The connection closes:
/// kept open, it would hold on to the memory of that head. The server has already read the head
/// by then: this limits what stays in memory, not a short burst (a limit on the read itself
/// needs `hyper-util` in place of `axum::serve`).
async fn limit_head(request: Request, next: Next) -> Response {
    if head_length(&request) <= MAX_HEAD {
        return next.run(request).await;
    }
    let close = [(header::CONNECTION, HeaderValue::from_static("close"))];
    (StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE, close).into_response()
}

/// Declared `Content-Length`, `None` if absent or unreadable.
fn content_length(headers: &HeaderMap) -> Option<usize> {
    headers
        .get(axum::http::header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BodyError {
    TooLarge,
    Timeout,
    /// No memory left for it.
    Busy,
}

fn body_read_timeout(limit: usize) -> Duration {
    if limit <= MAX_BODY {
        return BODY_READ_BASE;
    }
    let slices = u32::try_from(limit.div_ceil(BODY_READ_SLICE)).unwrap_or(u32::MAX);
    BODY_READ_BASE
        .saturating_add(Duration::from_secs(u64::from(slices)))
        .min(BODY_READ_MAX)
}

/// Reads a body of at most `max` bytes (and at most its declared `Content-Length`) within a
/// bounded timeout. To call only once the request has passed its checks.
async fn read_body(body: Body, headers: &HeaderMap, max: usize) -> Result<Bytes, BodyError> {
    let limit = match content_length(headers) {
        Some(declared) if declared > max => return Err(BodyError::TooLarge),
        Some(declared) => declared,
        None => max,
    };
    match tokio::time::timeout(body_read_timeout(limit), axum::body::to_bytes(body, limit)).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(_)) => Err(BodyError::TooLarge),
        Err(_) => Err(BodyError::Timeout),
    }
}

/// Reads a body of `length` bytes, its declared `Content-Length`, within the same timeout. Each piece
/// goes through `hold` before it is kept: a body that is announced and does not come holds nothing.
async fn read_packet(
    body: Body,
    length: usize,
    mut hold: impl FnMut(usize) -> bool,
) -> Result<Vec<u8>, BodyError> {
    let mut pieces = body.into_data_stream();
    let reading = async {
        // Only address space until it is written to.
        let mut packet = Vec::with_capacity(length);
        while let Some(piece) = pieces.next().await {
            let piece = piece.map_err(|_| BodyError::TooLarge)?;
            if piece.len() > length - packet.len() {
                return Err(BodyError::TooLarge);
            }
            if !hold(piece.len()) {
                return Err(BodyError::Busy);
            }
            packet.extend_from_slice(&piece);
        }
        Ok(packet)
    };
    tokio::time::timeout(body_read_timeout(length), reading)
        .await
        .unwrap_or(Err(BodyError::Timeout))
}

/// Status of an answer from a host or a PC, whose word is not taken for it: `1xx` are not answers,
/// and nothing is defined past `599`.
fn answer_status(status: u16) -> StatusCode {
    StatusCode::from_u16(status)
        .ok()
        .filter(|_| (200..=599).contains(&status))
        .unwrap_or(StatusCode::BAD_GATEWAY)
}

/// Bytes into text without a copy when they are not shared.
fn into_text(bytes: Bytes) -> Option<String> {
    String::from_utf8(Vec::from(bytes)).ok()
}

/// Serves the relay on `listener` until the process stops.
pub async fn serve(listener: TcpListener, config: Config) -> std::io::Result<()> {
    let listener = Listener {
        inner: listener,
        stall: config.write_stall,
    };
    let relay = Arc::new(Relay::new(config));
    tokio::spawn(sweeper(Arc::clone(&relay)));
    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/version", get(|| async { version() }))
        .route("/host", get(host::connect))
        .route("/j/{id}", get(guest::redirect))
        .route("/j/{id}/", get(guest::page))
        .route("/j/{id}/jam.js", get(guest::script))
        .route("/j/{id}/jam.css", get(guest::style))
        .route("/j/{id}/api/events", get(guest::events))
        .route("/j/{id}/api/{call}", post(guest::api))
        .route("/device", get(device::connect))
        .route("/d/{id}", post(device::call))
        // Bodies are read by `read_body` with their own limit: this one only covers a
        // future route that would use an `axum` body extractor.
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn(limit_head))
        .with_state(relay);
    axum::serve(listener, app.into_make_service_with_connect_info::<Peer>()).await
}

/// Closes the expired Jams and forgets the inactive addresses.
async fn sweeper(relay: Arc<Relay>) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let now = Instant::now();
        relay
            .jams
            .sweep(now, relay.config.lifetime, relay.config.grace);
        for rate in [
            &relay.creations,
            &relay.requests,
            &relay.device_calls,
            &relay.handshakes,
        ] {
            rate.lock().unwrap_or_else(|e| e.into_inner()).prune(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(length: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(length) = length {
            headers.insert("content-length", length.parse().unwrap());
        }
        headers
    }

    async fn read(
        body: &'static str,
        length: Option<&str>,
        max: usize,
    ) -> Result<Bytes, BodyError> {
        read_body(Body::from(body), &headers(length), max).await
    }

    #[tokio::test]
    async fn bodies_are_read_within_their_limits() {
        assert_eq!(read("abc", Some("3"), 8).await.as_deref(), Ok(&b"abc"[..]));
        assert_eq!(read("abc", None, 8).await.as_deref(), Ok(&b"abc"[..]));
        // Declared too large: refused without reading.
        assert_eq!(read("abc", Some("9"), 8).await, Err(BodyError::TooLarge));
        // Larger than declared, or than the limit without a declaration.
        assert_eq!(read("abcdef", Some("3"), 8).await, Err(BodyError::TooLarge));
        assert_eq!(read("abcdefghij", None, 8).await, Err(BodyError::TooLarge));
    }

    #[test]
    fn client_ip_uses_last_forwarded_for_header() {
        let mut cfg = Config::new("https://jam.example", "k");
        cfg.trust_proxy = true;
        let relay = Relay::new(cfg);
        let mut h = HeaderMap::new();
        h.append("x-forwarded-for", "1.1.1.1".parse().unwrap());
        h.append("x-forwarded-for", "2.2.2.2, 3.3.3.3".parse().unwrap());
        let peer = Peer::at("127.0.0.1:1234".parse().unwrap());
        assert_eq!(
            relay.client_ip(&peer, &h),
            "3.3.3.3".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn only_final_statuses_are_passed_on() {
        for status in [200, 204, 404, 503, 599] {
            assert_eq!(answer_status(status).as_u16(), status);
        }
        for status in [0, 99, 100, 101, 103, 199, 600, 999, 1000] {
            assert_eq!(answer_status(status), StatusCode::BAD_GATEWAY, "{status}");
        }
    }

    #[tokio::test]
    async fn a_packet_is_held_as_it_arrives() {
        let mut held = 0;
        let packet = read_packet(Body::from("abc"), 3, |n| {
            held += n;
            true
        });
        assert_eq!(packet.await.as_deref(), Ok(&b"abc"[..]));
        assert_eq!(held, 3);
        let refused = read_packet(Body::from("abc"), 3, |_| false).await;
        assert_eq!(refused, Err(BodyError::Busy));
        let longer = read_packet(Body::from("abcd"), 3, |_| true).await;
        assert_eq!(longer, Err(BodyError::TooLarge));
    }

    #[test]
    fn text_is_utf8_only() {
        assert_eq!(into_text(Bytes::from_static(b"ok")).as_deref(), Some("ok"));
        assert!(into_text(Bytes::from_static(b"\xff")).is_none());
    }
}
