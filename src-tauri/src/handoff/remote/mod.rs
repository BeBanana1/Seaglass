//! In-app remote control of the linked computer (#176), phone side, local network only.
//!
//! Unlike handoff and history sync, remote control never goes through the online relay: it
//! reuses the PC's local HTTP API (`POST /api/state`, `GET /api/events`, and the remote
//! playback/queue endpoints) directly on the Wi-Fi, sealed (#220, `handoff/lan.rs`).

mod protocol;
mod volume;
mod watch;

pub use protocol::RemoteAction;
pub(crate) use protocol::SseParser;

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::task::JoinHandle;

use super::Link;
use crate::i18n::tr;
use crate::jam::remote::RemoteView;
use watch::{set_error, spawn_watch};

pub const EVENT: &str = "remote-control-state";
/// Fired when Android hardware volume keys step the linked PC's volume (#192).
pub const VOLUME_EVENT: &str = "remote-volume-step";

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

struct Inner {
    pub(super) snapshot: RemoteControlSnapshot,
    pub(super) visible: bool,
    code_refused: bool,
    pub(super) link: Option<Link>,
    task: Option<JoinHandle<()>>,
    pub(super) generation: u64,
    pub(super) volume_keys_enabled: bool,
    pub(super) intercepting_keys: bool,
    #[cfg(target_os = "android")]
    pub(super) volume_keys_synced: Option<bool>,
    #[cfg(target_os = "android")]
    pub(super) volume_keys_task: Option<tauri::async_runtime::JoinHandle<()>>,
    pub(super) pending_volume: Option<volume::PendingVolume>,
    pub(super) volume_seq: u64,
    pub(super) volume_task: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            snapshot: RemoteControlSnapshot::default(),
            visible: true,
            code_refused: false,
            link: None,
            task: None,
            generation: 0,
            volume_keys_enabled: false,
            intercepting_keys: false,
            #[cfg(target_os = "android")]
            volume_keys_synced: Some(false),
            #[cfg(target_os = "android")]
            volume_keys_task: None,
            pending_volume: None,
            volume_seq: 0,
            volume_task: None,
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
                inner.code_refused = false;
                inner.link = None;
                volume::clear_volume_step(&mut inner);
                let next = RemoteControlSnapshot::default();
                let changed = inner.snapshot != next;
                inner.snapshot = next.clone();
                volume::sync_volume_keys(&mut inner, &self.inner);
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
        let host = link.here().info().host;
        let snap = match self.inner.lock() {
            Ok(mut inner) => {
                // Keep the active watch stream intact when already targeting this computer, with this
                // code: after a new one (#457), the former link would only be refused.
                if initial.is_none()
                    && inner.snapshot.target == PlaybackTarget::Computer
                    && inner.snapshot.connection != RemoteConnection::Error
                    && inner.task.is_some()
                    && inner
                        .link
                        .as_ref()
                        .is_some_and(|l| l.code == link.code && l.here().info().host == host)
                {
                    return inner.snapshot.clone();
                }
                if let Some(task) = inner.task.take() {
                    task.abort();
                }
                inner.generation = inner.generation.wrapping_add(1);
                let generation = inner.generation;
                inner.code_refused = false;
                inner.link = Some(link.clone());
                volume::clear_volume_step(&mut inner);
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
                volume::sync_volume_keys(&mut inner, &self.inner);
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
        if !visible {
            volume::clear_volume_step(&mut inner);
        }
        volume::sync_volume_keys(&mut inner, &self.inner);
        if inner.snapshot.target != PlaybackTarget::Computer {
            return;
        }
        if !visible {
            if let Some(task) = inner.task.take() {
                task.abort();
            }
            inner.generation = inner.generation.wrapping_add(1);
        } else if !inner.code_refused
            && let Some(link) = inner.link.clone()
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
        let is_volume = matches!(action, RemoteAction::Volume { .. });
        let (path, body) = action.to_request()?;
        let (link, generation) = {
            let mut inner = self
                .inner
                .lock()
                .map_err(|_| tr("télécommande indisponible", "remote unavailable").to_owned())?;
            if inner.snapshot.target != PlaybackTarget::Computer {
                return Err(tr("aucun ordinateur actif", "no active computer").to_owned());
            }
            let Some(link) = inner.link.clone() else {
                return Err(tr("aucun ordinateur lié", "no linked computer").to_owned());
            };
            if is_volume {
                volume::clear_volume_step(&mut inner);
            }
            (link, inner.generation)
        };
        if let Err(err) = link.post_remote_lan(path, body).await {
            if err.is_fatal() {
                set_error(&self.inner, app, generation, &err, true).await;
            }
            return Err(err.message().await);
        }
        Ok(())
    }
}
