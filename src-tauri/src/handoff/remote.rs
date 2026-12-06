//! In-app remote control of the linked computer (#176), phone side, local network only.
//!
//! Unlike handoff and history sync, remote control never goes through the online relay: it
//! reuses the PC's local HTTP API (`POST /api/state`, `GET /api/events?code=…`, and the
//! remote playback/queue endpoints) directly on the Wi-Fi.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::task::JoinHandle;

use super::Link;
use super::transport::RemoteError;
use crate::i18n::tr;
use crate::jam::remote::RemoteView;
use crate::player::volume::Volume;
use crate::player::{QueuePart, Repeat};

pub const EVENT: &str = "remote-control-state";

const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(45);
const INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(15);
const MAX_SSE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum PlaybackTarget {
    #[default]
    Phone,
    Computer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum RemoteConnection {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Error,
}

/// Snapshot of the phone's active playback target and the mirrored PC state (#176).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct RemoteControlSnapshot {
    pub target: PlaybackTarget,
    pub connection: RemoteConnection,
    pub error: Option<String>,
    pub host: Option<String>,
    pub view: Option<RemoteView>,
}

/// Playback or queue command sent to the linked computer over the local network (#176).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum RemoteAction {
    SetPaused {
        paused: bool,
    },
    Next,
    Previous,
    Seek {
        seconds: f64,
    },
    Volume {
        level: u8,
    },
    Muted {
        muted: bool,
    },
    Shuffle {
        enabled: bool,
    },
    Repeat {
        mode: Repeat,
    },
    Jump {
        part: QueuePart,
        index: usize,
        #[cfg_attr(test, ts(type = "number"))]
        track_id: u64,
    },
    Remove {
        #[cfg_attr(test, ts(type = "number"))]
        track_id: u64,
    },
}

impl RemoteAction {
    /// Validates parameters and encodes the `(path, json_body)` expected by `jam/remote/api`.
    pub(crate) fn to_request(&self) -> Result<(&'static str, Option<Vec<u8>>), String> {
        let json = |value: serde_json::Value| serde_json::to_vec(&value).map_err(|e| e.to_string());
        match self {
            Self::SetPaused { paused } => Ok((
                "api/pause",
                Some(json(serde_json::json!({ "paused": paused }))?),
            )),
            Self::Next => Ok(("api/next", None)),
            Self::Previous => Ok(("api/previous", None)),
            Self::Seek { seconds } => {
                if !seconds.is_finite() || *seconds < 0.0 {
                    return Err(tr("position invalide", "invalid position").to_owned());
                }
                Ok((
                    "api/seek",
                    Some(json(serde_json::json!({ "seconds": seconds }))?),
                ))
            }
            Self::Volume { level } => {
                let valid = Volume::validate(*level).map_err(|e| e.to_string())?;
                Ok((
                    "api/volume",
                    Some(json(serde_json::json!({ "level": valid }))?),
                ))
            }
            Self::Muted { muted } => Ok((
                "api/mute",
                Some(json(serde_json::json!({ "muted": muted }))?),
            )),
            Self::Shuffle { enabled } => Ok((
                "api/shuffle",
                Some(json(serde_json::json!({ "enabled": enabled }))?),
            )),
            Self::Repeat { mode } => Ok((
                "api/repeat",
                Some(json(serde_json::json!({ "mode": mode }))?),
            )),
            Self::Jump {
                part,
                index,
                track_id,
            } => Ok((
                "api/jump",
                Some(json(serde_json::json!({
                    "part": part,
                    "index": index,
                    "trackId": track_id,
                }))?),
            )),
            Self::Remove { track_id } => Ok((
                "api/remove",
                Some(json(serde_json::json!({ "trackId": track_id }))?),
            )),
        }
    }
}

/// Bounded incremental parser for `text/event-stream` (`data:` payloads separated by blank lines).
#[derive(Debug, Default)]
pub(crate) struct SseParser {
    line_buf: Vec<u8>,
    data: String,
}

impl SseParser {
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, ()> {
        let mut events = Vec::new();
        for &byte in chunk {
            if byte == b'\n' {
                let line_len = self.line_buf.len();
                let slice = if self.line_buf.last() == Some(&b'\r') {
                    &self.line_buf[..line_len - 1]
                } else {
                    &self.line_buf[..]
                };
                if slice.is_empty() {
                    if !self.data.is_empty() {
                        events.push(std::mem::take(&mut self.data));
                    }
                } else if let Some(rest) = slice.strip_prefix(b"data:") {
                    let payload = rest.strip_prefix(b" ").unwrap_or(rest);
                    let text = std::str::from_utf8(payload).map_err(|_| ())?;
                    if self.data.len() + text.len() + 1 > MAX_SSE_BYTES {
                        return Err(());
                    }
                    if !self.data.is_empty() {
                        self.data.push('\n');
                    }
                    self.data.push_str(text);
                }
                self.line_buf.clear();
            } else {
                if self.line_buf.len() >= MAX_SSE_BYTES {
                    return Err(());
                }
                self.line_buf.push(byte);
            }
        }
        Ok(events)
    }
}

struct Inner {
    snapshot: RemoteControlSnapshot,
    visible: bool,
    link: Option<Link>,
    task: Option<JoinHandle<()>>,
    generation: u64,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            snapshot: RemoteControlSnapshot::default(),
            visible: true,
            link: None,
            task: None,
            generation: 0,
        }
    }
}

/// Managed Tauri state tracking whether the app targets the phone or the linked PC (#176).
#[derive(Default)]
pub struct RemoteControlState {
    inner: Arc<Mutex<Inner>>,
}

impl RemoteControlState {
    pub fn snapshot(&self) -> RemoteControlSnapshot {
        self.inner
            .lock()
            .map(|g| g.snapshot.clone())
            .unwrap_or_default()
    }

    pub fn is_computer(&self) -> bool {
        self.inner
            .lock()
            .is_ok_and(|g| g.snapshot.target == PlaybackTarget::Computer)
    }

    pub fn select_phone(&self, app: &AppHandle) -> RemoteControlSnapshot {
        let (snap, changed) = match self.inner.lock() {
            Ok(mut inner) => {
                if let Some(task) = inner.task.take() {
                    task.abort();
                }
                inner.generation = inner.generation.wrapping_add(1);
                inner.link = None;
                let next = RemoteControlSnapshot::default();
                let changed = inner.snapshot != next;
                inner.snapshot = next.clone();
                (next, changed)
            }
            Err(_) => return RemoteControlSnapshot::default(),
        };
        if changed {
            let _ = app.emit(EVENT, &snap);
        }
        snap
    }

    pub fn select_computer(
        &self,
        app: &AppHandle,
        link: Link,
        initial: Option<RemoteView>,
    ) -> RemoteControlSnapshot {
        let host = link.info().host;
        let snap = match self.inner.lock() {
            Ok(mut inner) => {
                if let Some(task) = inner.task.take() {
                    task.abort();
                }
                inner.generation = inner.generation.wrapping_add(1);
                let generation = inner.generation;
                inner.link = Some(link.clone());
                inner.snapshot = RemoteControlSnapshot {
                    target: PlaybackTarget::Computer,
                    connection: if initial.is_some() {
                        RemoteConnection::Connected
                    } else {
                        RemoteConnection::Connecting
                    },
                    error: None,
                    host: Some(host),
                    view: initial,
                };
                if inner.visible {
                    inner.task = Some(spawn_watch(
                        app.clone(),
                        Arc::clone(&self.inner),
                        link,
                        generation,
                    ));
                }
                inner.snapshot.clone()
            }
            Err(_) => return RemoteControlSnapshot::default(),
        };
        let _ = app.emit(EVENT, &snap);
        snap
    }

    pub fn set_visible(&self, app: &AppHandle, visible: bool) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        if inner.visible == visible {
            return;
        }
        inner.visible = visible;
        if inner.snapshot.target != PlaybackTarget::Computer {
            return;
        }
        if !visible {
            if let Some(task) = inner.task.take() {
                task.abort();
            }
            inner.generation = inner.generation.wrapping_add(1);
        } else if let Some(link) = inner.link.clone()
            && inner.task.is_none()
        {
            inner.generation = inner.generation.wrapping_add(1);
            let generation = inner.generation;
            inner.task = Some(spawn_watch(
                app.clone(),
                Arc::clone(&self.inner),
                link,
                generation,
            ));
        }
    }

    pub async fn send_action(&self, app: &AppHandle, action: RemoteAction) -> Result<(), String> {
        let (path, body) = action.to_request()?;
        let (link, generation) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| tr("télécommande indisponible", "remote unavailable").to_owned())?;
            if inner.snapshot.target != PlaybackTarget::Computer {
                return Err(tr("aucun ordinateur actif", "no active computer").to_owned());
            }
            let Some(link) = inner.link.clone() else {
                return Err(tr("aucun ordinateur lié", "no linked computer").to_owned());
            };
            (link, inner.generation)
        };
        if let Err(err) = link.post_remote_lan(path, body).await {
            if err.is_fatal() {
                set_error(&self.inner, app, generation, &err, true);
            }
            return Err(err.message());
        }
        Ok(())
    }
}

fn spawn_watch(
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

fn set_connected(inner: &Arc<Mutex<Inner>>, app: &AppHandle, generation: u64, view: RemoteView) {
    let snap = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        if guard.generation != generation || guard.snapshot.target != PlaybackTarget::Computer {
            return;
        }
        let next = RemoteControlSnapshot {
            target: PlaybackTarget::Computer,
            connection: RemoteConnection::Connected,
            error: None,
            host: guard.snapshot.host.clone(),
            view: Some(view),
        };
        if guard.snapshot == next {
            return;
        }
        guard.snapshot = next.clone();
        next
    };
    let _ = app.emit(EVENT, &snap);
}

fn set_error(
    inner: &Arc<Mutex<Inner>>,
    app: &AppHandle,
    generation: u64,
    err: &RemoteError,
    stop_task: bool,
) {
    let snap = {
        let Ok(mut guard) = inner.lock() else {
            return;
        };
        if guard.generation != generation || guard.snapshot.target != PlaybackTarget::Computer {
            return;
        }
        if stop_task {
            if let Some(task) = guard.task.take() {
                task.abort();
            }
            guard.generation = guard.generation.wrapping_add(1);
        }
        let next = RemoteControlSnapshot {
            target: PlaybackTarget::Computer,
            connection: RemoteConnection::Error,
            error: Some(err.message()),
            host: guard.snapshot.host.clone(),
            view: if err.is_fatal() {
                None
            } else {
                guard.snapshot.view.clone()
            },
        };
        if guard.snapshot == next {
            return;
        }
        guard.snapshot = next.clone();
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
                set_connected(&inner, &app, generation, view);
                backoff = INITIAL_BACKOFF;
            }
            Err(err) => {
                set_error(&inner, &app, generation, &err, err.is_fatal());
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
                set_error(&inner, &app, generation, &err, err.is_fatal());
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
    let mut response = client
        .get(link.events_url())
        .send()
        .await
        .map_err(|_| RemoteError::Unreachable)?;
    match response.status().as_u16() {
        200 => {}
        401 => return Err(RemoteError::CodeRefused),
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
                Ok(view) => set_connected(inner, app, generation, view),
                Err(e) => tracing::warn!("Remote control: ignored malformed SSE state ({e})"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_actions_validate_and_encode() {
        assert_eq!(
            RemoteAction::SetPaused { paused: true }
                .to_request()
                .unwrap(),
            ("api/pause", Some(br#"{"paused":true}"#.to_vec()))
        );
        assert_eq!(RemoteAction::Next.to_request().unwrap(), ("api/next", None));
        assert_eq!(
            RemoteAction::Previous.to_request().unwrap(),
            ("api/previous", None)
        );
        assert_eq!(
            RemoteAction::Seek { seconds: 42.5 }.to_request().unwrap(),
            ("api/seek", Some(br#"{"seconds":42.5}"#.to_vec()))
        );
        assert!(RemoteAction::Seek { seconds: -1.0 }.to_request().is_err());
        assert!(
            RemoteAction::Seek { seconds: f64::NAN }
                .to_request()
                .is_err()
        );
        assert_eq!(
            RemoteAction::Volume { level: 75 }.to_request().unwrap(),
            ("api/volume", Some(br#"{"level":75}"#.to_vec()))
        );
        assert!(RemoteAction::Volume { level: 101 }.to_request().is_err());
        assert_eq!(
            RemoteAction::Muted { muted: true }.to_request().unwrap(),
            ("api/mute", Some(br#"{"muted":true}"#.to_vec()))
        );
        assert_eq!(
            RemoteAction::Shuffle { enabled: true }
                .to_request()
                .unwrap(),
            ("api/shuffle", Some(br#"{"enabled":true}"#.to_vec()))
        );
        assert_eq!(
            RemoteAction::Repeat { mode: Repeat::One }
                .to_request()
                .unwrap(),
            ("api/repeat", Some(br#"{"mode":"one"}"#.to_vec()))
        );
        let (path, body) = RemoteAction::Jump {
            part: QueuePart::Manual,
            index: 2,
            track_id: 99,
        }
        .to_request()
        .unwrap();
        assert_eq!(path, "api/jump");
        let parsed: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!({ "part": "manual", "index": 2, "trackId": 99 })
        );
        assert_eq!(
            RemoteAction::Remove { track_id: 99 }.to_request().unwrap(),
            ("api/remove", Some(br#"{"trackId":99}"#.to_vec()))
        );
        let jump: RemoteAction =
            serde_json::from_str(r#"{"kind":"jump","part":"manual","index":2,"trackId":99}"#)
                .unwrap();
        assert_eq!(
            jump,
            RemoteAction::Jump {
                part: QueuePart::Manual,
                index: 2,
                track_id: 99
            }
        );
        let remove: RemoteAction =
            serde_json::from_str(r#"{"kind":"remove","trackId":99}"#).unwrap();
        assert_eq!(remove, RemoteAction::Remove { track_id: 99 });
    }

    #[test]
    fn sse_parser_handles_chunks_crlf_pings_and_overflow() {
        let mut parser = SseParser::default();
        assert!(
            parser
                .push(b"retry: 3000\r\n\r\n: ping\n\n")
                .unwrap()
                .is_empty()
        );
        assert!(parser.push(b"data: {\"paused\"").unwrap().is_empty());
        assert_eq!(
            parser
                .push(b":false}\r\n\r\ndata: {\"paused\":true}\n\n")
                .unwrap(),
            vec![r#"{"paused":false}"#, r#"{"paused":true}"#]
        );
        // Multi-line data event.
        assert_eq!(
            parser.push(b"data: line1\ndata:line2\n\n").unwrap(),
            vec!["line1\nline2"]
        );
        // Oversized line fails closed.
        let mut bounded = SseParser::default();
        let big = vec![b'a'; MAX_SSE_BYTES + 1];
        assert!(bounded.push(&big).is_err());
    }
}
