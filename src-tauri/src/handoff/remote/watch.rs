//! Connection to the linked computer for remote control (#176): its state over
//! `POST /api/state`, then its Server-Sent Events stream, reconnected with a backoff while
//! the app is visible and the PC is the target.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::task::JoinHandle;

use super::{
    EVENT, Inner, PlaybackTarget, RemoteConnection, RemoteControlSnapshot, SseParser, volume,
};
use crate::handoff::Link;
use crate::handoff::transport::RemoteError;
use crate::jam::remote::RemoteView;

const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(45);
/// Wait for the head of the state stream's answer, which the PC sends at once: the stream's client
/// has no timeout of its own, and a PC that fell asleep would leave it waiting (#535).
const STREAM_OPEN_TIMEOUT: Duration = Duration::from_secs(10);
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(15);

pub(super) fn spawn_watch(
    app: AppHandle,
    inner: Arc<Mutex<Inner>>,
    link: Link,
    generation: u64,
) -> JoinHandle<()> {
    tokio::spawn(watch_loop(app, inner, link, generation))
}

fn is_current(inner: &Arc<Mutex<Inner>>, generation: u64) -> bool {
    inner
        .lock()
        .is_ok_and(|g| g.generation == generation && g.snapshot.target == PlaybackTarget::Computer)
}

fn set_connected(
    inner: &Arc<Mutex<Inner>>,
    app: &AppHandle,
    link: &Link,
    generation: u64,
    mut view: RemoteView,
) {
    // The call that gave this state may have found the PC at another address (#388).
    let host = link.here().info().host;
    let snap = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        if guard.generation != generation || guard.snapshot.target != PlaybackTarget::Computer {
            return;
        }
        volume::apply_pending_volume(&mut guard, &mut view);
        let next = RemoteControlSnapshot {
            target: PlaybackTarget::Computer,
            connection: RemoteConnection::Connected,
            error: None,
            host: Some(host),
            view: Some(view),
        };
        let changed = guard.snapshot != next;
        guard.snapshot = next.clone();
        volume::sync_volume_keys(&mut guard, inner);
        if !changed {
            return;
        }
        next
    };
    let _ = app.emit(EVENT, &snap);
}

pub(super) async fn set_error(
    inner: &Arc<Mutex<Inner>>,
    app: &AppHandle,
    generation: u64,
    err: &RemoteError,
    stop_task: bool,
) {
    // Before the lock: it may ask Android about its permission (#385).
    let message = err.message().await;
    let snap = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        if guard.generation != generation || guard.snapshot.target != PlaybackTarget::Computer {
            return;
        }
        if matches!(err, RemoteError::CodeRefused) {
            guard.code_refused = true;
        }
        volume::clear_volume_step(&mut guard);
        if stop_task {
            if let Some(task) = guard.task.take() {
                task.abort();
            }
            guard.generation = guard.generation.wrapping_add(1);
        }
        let next = RemoteControlSnapshot {
            target: PlaybackTarget::Computer,
            connection: RemoteConnection::Error,
            error: Some(message),
            host: guard.snapshot.host.clone(),
            view: if err.is_fatal() {
                None
            } else {
                guard.snapshot.view.clone()
            },
        };
        let changed = guard.snapshot != next;
        guard.snapshot = next.clone();
        volume::sync_volume_keys(&mut guard, inner);
        if !changed {
            return;
        }
        next
    };
    let _ = app.emit(EVENT, &snap);
}

async fn watch_loop(app: AppHandle, inner: Arc<Mutex<Inner>>, link: Link, generation: u64) {
    let mut backoff = INITIAL_BACKOFF;
    loop {
        if !is_current(&inner, generation) {
            return;
        }
        // Check `POST /api/state` first: `/api/events` on a handoffs-only PC answers 200 and
        // stays silent, whereas `POST /api/state` returns 404 immediately.
        match link.fetch_remote_view_lan().await {
            Ok(view) => {
                set_connected(&inner, &app, &link, generation, view);
                backoff = INITIAL_BACKOFF;
            }
            Err(err) => {
                set_error(&inner, &app, generation, &err, err.is_fatal()).await;
                if err.is_fatal() {
                    return;
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(MAX_BACKOFF);
                continue;
            }
        }
        match stream_events(&inner, &app, &link, generation).await {
            Ok(()) => return,
            Err(err) => {
                if !is_current(&inner, generation) {
                    return;
                }
                set_error(&inner, &app, generation, &err, err.is_fatal()).await;
                if err.is_fatal() {
                    return;
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

async fn stream_events(
    inner: &Arc<Mutex<Inner>>,
    app: &AppHandle,
    link: &Link,
    generation: u64,
) -> Result<(), RemoteError> {
    let client = Link::lan_stream_client().ok_or(RemoteError::Unreachable)?;
    let request = client.get(link.events_url().await?).send();
    let mut response = tokio::time::timeout(STREAM_OPEN_TIMEOUT, request)
        .await
        .map_err(|_| RemoteError::Unreachable)?
        .map_err(|_| RemoteError::Unreachable)?;
    match response.status().as_u16() {
        200 => {}
        // The single-use token, not the code: too old (the phone slept in between) or forgotten by
        // the PC, which restarted. Tried again (#457): `POST /api/state` says if the code is refused.
        401 => return Err(RemoteError::Unreachable),
        404 => return Err(RemoteError::RemoteDisabled),
        429 => return Err(RemoteError::RateLimited),
        _ => return Err(RemoteError::Unreachable),
    }
    let mut parser = SseParser::default();
    loop {
        if !is_current(inner, generation) {
            return Ok(());
        }
        let chunk = match tokio::time::timeout(STREAM_IDLE_TIMEOUT, response.chunk()).await {
            Ok(Ok(Some(bytes))) => bytes,
            Ok(Ok(None)) | Ok(Err(_)) | Err(_) => return Err(RemoteError::Unreachable),
        };
        let payloads = parser.push(&chunk).map_err(|()| RemoteError::Unreachable)?;
        for payload in payloads {
            match serde_json::from_str::<RemoteView>(&payload) {
                Ok(view) => set_connected(inner, app, link, generation, view),
                Err(e) => tracing::warn!("Remote control: ignored malformed SSE state ({e})"),
            }
        }
    }
}
