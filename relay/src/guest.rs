//! Guest side: the Jam page, API calls forwarded to the host, state stream.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Redirect, Response};
use futures_util::stream;

use crate::jams::{CodeError, ForwardError};
use crate::{BodyError, MAX_BODY, Relay, into_text, read_body};

/// The page is the local Jam's: one set of files to maintain, and one list of the script's
/// files (`script.rs`, #45).
const PAGE: &str = include_str!("../../src-tauri/src/jam/page/index.html");
const SCRIPT: &str = include!("../../src-tauri/src/jam/page/script.rs");
const STYLE: &str = include_str!("../../src-tauri/src/jam/page/jam.css");

/// Same policy as the local Jam.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
                   img-src https://resources.tidal.com; connect-src 'self'; \
                   base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Longest name of an API call (`blind-answer`) and code as typed by a guest, in bytes: the
/// Jam's own is 32 at most, spaces and dashes do not count (`limits::code_matches`). Both go into
/// the message to the host, whose app closes the connection on a message over 256 KiB: without
/// a limit, a single guest could cut the Jam for everyone.
const MAX_CALL: usize = 32;
const MAX_CODE: usize = 64;

const ENDED: &str = "Cette Jam est terminée. / This Jam has ended.";

fn reply(status: StatusCode, content_type: &'static str, body: impl Into<String>) -> Response {
    let mut response = (status, body.into()).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    secure(headers);
    response
}

fn secure(headers: &mut HeaderMap) {
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
}

fn error(status: StatusCode, kind: &str) -> Response {
    reply(
        status,
        "application/json",
        serde_json::json!({ "error": kind }).to_string(),
    )
}

fn ended() -> Response {
    reply(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", ENDED)
}

fn exists(relay: &Relay, id: &str) -> bool {
    relay.jams.get(id).is_some()
}

pub async fn redirect(State(relay): State<Arc<Relay>>, Path(id): Path<String>) -> Response {
    if !exists(&relay, &id) {
        return ended();
    }
    Redirect::permanent(&format!("/j/{id}/")).into_response()
}

pub async fn page(State(relay): State<Arc<Relay>>, Path(id): Path<String>) -> Response {
    if !exists(&relay, &id) {
        return ended();
    }
    reply(StatusCode::OK, "text/html; charset=utf-8", PAGE)
}

pub async fn script() -> Response {
    reply(StatusCode::OK, "text/javascript; charset=utf-8", SCRIPT)
}

pub async fn style() -> Response {
    reply(StatusCode::OK, "text/css; charset=utf-8", STYLE)
}

/// API call (`join`, `search`, `add`, `state`) forwarded as is to the host. The body is
/// only read once the rate limit and the Jam have let the call through.
pub async fn api(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((id, call)): Path<(String, String)>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let ip = relay.client_ip(peer, &headers);
    if !Relay::allow(&relay.requests, ip) {
        return error(StatusCode::TOO_MANY_REQUESTS, "slow");
    }
    let Some(jam) = relay.jams.get(&id) else {
        return error(StatusCode::NOT_FOUND, "ended");
    };
    if call.len() > MAX_CALL {
        return reply(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "");
    }
    let code = headers.get("x-jam-code").and_then(|v| v.to_str().ok());
    // Never the Jam's code: same answer as the host's to a wrong one.
    if code.is_some_and(|code| code.len() > MAX_CODE) {
        return error(StatusCode::UNAUTHORIZED, "code");
    }
    let code = code.map(str::to_owned);
    let body = match read_body(body, &headers, MAX_BODY).await {
        Ok(body) => body,
        Err(BodyError::TooLarge) => return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
        Err(BodyError::Timeout) => return error(StatusCode::REQUEST_TIMEOUT, "timeout"),
    };
    let Some(body) = into_text(body) else {
        return error(StatusCode::BAD_REQUEST, "body");
    };
    // Not held while the host answers.
    drop(headers);
    match jam.forward(ip, format!("/api/{call}"), code, body).await {
        Ok(answer) => {
            let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::BAD_GATEWAY);
            reply(status, "application/json", answer.body)
        }
        // The host lost the network: the page says so, it can come back.
        Err(ForwardError::Offline) => error(StatusCode::SERVICE_UNAVAILABLE, "offline"),
        Err(ForwardError::Busy) => error(StatusCode::SERVICE_UNAVAILABLE, "busy"),
    }
}

/// State stream (`EventSource`, code in the query: it sets no header).
pub async fn events(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let ip = relay.client_ip(peer, &headers);
    if !Relay::allow(&relay.requests, ip) {
        return error(StatusCode::TOO_MANY_REQUESTS, "slow");
    }
    let Some(jam) = relay.jams.get(&id) else {
        return error(StatusCode::NOT_FOUND, "ended");
    };
    let given = query.get("code").map_or("", String::as_str);
    match jam.check_code(ip, given) {
        Ok(()) => {}
        Err(CodeError::Wrong) => return error(StatusCode::UNAUTHORIZED, "code"),
        Err(CodeError::Blocked) => return error(StatusCode::TOO_MANY_REQUESTS, "blocked"),
    }
    let Some(slot) = jam.open_stream(relay.config.max_streams) else {
        return error(StatusCode::TOO_MANY_REQUESTS, "slow");
    };
    let Some(mut updates) = jam.subscribe() else {
        return error(StatusCode::NOT_FOUND, "ended");
    };
    drop(jam);
    updates.mark_changed();
    let first = Event::default()
        .retry(Duration::from_secs(3))
        .comment("seaglass");
    let changes = stream::unfold((updates, slot), |(mut updates, slot)| async move {
        loop {
            // Jam closed: the stream ends.
            updates.changed().await.ok()?;
            let data = Arc::clone(&updates.borrow_and_update());
            if !data.is_empty() {
                let event = Event::default().data(&*data);
                return Some((Ok::<_, Infallible>(event), (updates, slot)));
            }
        }
    });
    let events = futures_util::StreamExt::chain(stream::once(async { Ok(first) }), changes);
    let mut response = Sse::new(events)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(20)))
        .into_response();
    secure(response.headers_mut());
    response
}
