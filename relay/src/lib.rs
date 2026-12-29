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
pub mod jams;
pub mod limits;
pub mod protocol;

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use devices::Devices;
use jams::Registry;
use limits::Rate;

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
/// Encrypted packet from the phone to its PC (history batch, handed-off queue: 4 MiB at
/// most in plain text, base64 included).
const MAX_DEVICE_BODY: usize = 8 * 1024 * 1024;
/// Message from a PC (encrypted answer, JSON envelope included). Largest measured on
/// 2026-11-25: about 2.4 MiB, a handoff at the limits the phone accepts (20,000 tracks in
/// the context, 2,000 in the manual queue); a full history batch is about 2 MiB.
const MAX_DEVICE_MESSAGE: usize = 4 * 1024 * 1024;
/// Phone packets held in memory at the same time, all devices together, in KiB. A packet
/// reserves its `Content-Length`; beyond the budget, `503 busy`,
/// which the phone treats as an unreachable PC (history sync tries again later, a handoff
/// can be retried).
const DEVICE_UPLOAD_BUDGET_KIB: usize = 16 * 1024;
/// Maximum concurrent upload budget reserved by a single device, in KiB.
pub(crate) const DEVICE_MAX_UPLOAD_KIB: usize = MAX_DEVICE_BODY / 1024;
/// PC connections read at the same time (`device::run`): a PC is only read while its phone
/// awaits an answer, and with one of these slots, released after each message.
///
/// **Memory budget** (container: 128 MiB): uploads are held twice while forwarded (body,
/// then the message to the PC), 2 × 16 MiB; a message read is held twice while parsed
/// (frame, then the answer's body), 4 slots × 2 × 4 MiB; what idle connections keep, 2
/// `KEPT_SLOTS` × (8 + 4 MiB) and 200 × 2 `KEPT_MESSAGE`, about 37 MiB; 20 Jams with 256 KiB
/// host messages, about 10 MiB; the process itself, about 5 MiB. About 115 MiB in all.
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
const PRE_HELLO_SLOTS: usize = 8;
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
    /// Memory left for phone packets, in KiB (`DEVICE_UPLOAD_BUDGET_KIB`).
    device_uploads: Semaphore,
    /// PC connections that may be read now (`DEVICE_READ_SLOTS`).
    device_reads: Semaphore,
    /// PC connections that may stay open after a large message (`KEPT_SLOTS`).
    device_kept: Semaphore,
    /// Concurrent WebSocket connections awaiting `Hello`.
    pre_hello: Arc<Semaphore>,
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
            device_uploads: Semaphore::new(DEVICE_UPLOAD_BUDGET_KIB),
            device_reads: Semaphore::new(DEVICE_READ_SLOTS),
            device_kept: Semaphore::new(KEPT_SLOTS),
            pre_hello: Arc::new(Semaphore::new(PRE_HELLO_SLOTS)),
            jams: Registry::default(),
            devices: Devices::default(),
            config,
        }
    }

    /// Address counted by every limit and passed to the host: see `limits::network`.
    fn client_ip(&self, peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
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
        limits::network(forwarded.unwrap_or(peer.ip()))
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

/// Bytes into text without a copy when they are not shared.
fn into_text(bytes: Bytes) -> Option<String> {
    String::from_utf8(Vec::from(bytes)).ok()
}

/// Serves the relay on `listener` until the process stops.
pub async fn serve(listener: TcpListener, config: Config) -> std::io::Result<()> {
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
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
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
        let peer = "127.0.0.1:1234".parse().unwrap();
        assert_eq!(
            relay.client_ip(peer, &h),
            "3.3.3.3".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn text_is_utf8_only() {
        assert_eq!(into_text(Bytes::from_static(b"ok")).as_deref(), Some("ok"));
        assert!(into_text(Bytes::from_static(b"\xff")).is_none());
    }
}
