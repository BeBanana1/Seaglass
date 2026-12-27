//! Foreground hardware volume key control for the linked computer (#192).
//!
//! Android hardware volume presses step the PC's volume optimistically and drive a throttle +
//! trailing-flush loop (`VOLUME_COALESCE`) so rapid taps or held keys send immediately on the
//! first press and stay within rate limits without dropping steps.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use super::{
    EVENT, Inner, PlaybackTarget, RemoteAction, RemoteConnection, RemoteControlState, VOLUME_EVENT,
    set_error,
};
use crate::handoff::Link;
use crate::jam::remote::RemoteView;

const VOLUME_COALESCE: Duration = Duration::from_millis(90);
const PENDING_VOLUME_TTL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PendingVolume {
    pub(super) target: u8,
    pub(super) muted: bool,
    pub(super) sent: Option<u8>,
    pub(super) rollback: (u8, bool),
    pub(super) updated_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct VolumeStep {
    pub(super) level: u8,
    pub(super) muted: bool,
    pub(super) display: u8,
    pub(super) send: bool,
}

impl RemoteControlState {
    /// Updates whether foreground hardware volume keys control the linked PC (#192).
    pub fn set_volume_keys_enabled(&self, _app: &AppHandle, enabled: bool) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        if inner.volume_keys_enabled == enabled {
            return;
        }
        inner.volume_keys_enabled = enabled;
        if !enabled {
            clear_volume_step(&mut inner);
        }
        sync_volume_keys(&mut inner, &self.inner);
    }

    /// Applies a hardware volume key step (`delta` in percentage points) and throttles HTTP
    /// updates sent to the linked PC (#192).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn step_volume(&self, app: &AppHandle, delta: i8) {
        let Some((snap, display)) = (|| -> Option<(Option<super::RemoteControlSnapshot>, u8)> {
            let mut inner = self.inner.lock().ok()?;
            if !should_intercept_volume_keys(
                inner.volume_keys_enabled,
                inner.visible,
                inner.snapshot.target,
                inner.snapshot.connection,
            ) {
                return None;
            }
            let link = inner.link.clone()?;
            if inner.volume_task.is_none()
                && inner
                    .pending_volume
                    .as_ref()
                    .is_some_and(|p| p.updated_at.elapsed() >= PENDING_VOLUME_TTL)
            {
                inner.pending_volume = None;
            }
            let view = inner.snapshot.view.as_ref()?;
            let (cur_level, cur_muted) = inner
                .pending_volume
                .as_ref()
                .map(|p| (p.target, p.muted))
                .unwrap_or((view.volume, view.muted));
            let step = plan_step(cur_level, cur_muted, delta);
            if !step.send {
                return Some((None, step.display));
            }
            let existing_sent = inner.pending_volume.as_ref().and_then(|p| p.sent);
            let rollback = inner
                .pending_volume
                .as_ref()
                .map(|p| p.rollback)
                .unwrap_or((view.volume, view.muted));
            inner.pending_volume = Some(PendingVolume {
                target: step.level,
                muted: step.muted,
                sent: existing_sent,
                rollback,
                updated_at: Instant::now(),
            });
            if let Some(view) = inner.snapshot.view.as_mut() {
                view.volume = step.level;
                view.muted = step.muted;
            }
            if inner.volume_task.is_none() {
                let generation = inner.generation;
                let seq = inner.volume_seq;
                inner.volume_task = Some(tauri::async_runtime::spawn(volume_sender_loop(
                    app.clone(),
                    Arc::clone(&self.inner),
                    link,
                    generation,
                    seq,
                )));
            }
            Some((Some(inner.snapshot.clone()), step.display))
        })() else {
            return;
        };
        if let Some(snap) = snap {
            let _ = app.emit(EVENT, &snap);
        }
        let _ = app.emit(VOLUME_EVENT, display);
    }
}

pub(super) fn should_intercept_volume_keys(
    enabled: bool,
    visible: bool,
    target: PlaybackTarget,
    connection: RemoteConnection,
) -> bool {
    enabled
        && visible
        && target == PlaybackTarget::Computer
        && connection == RemoteConnection::Connected
}

/// Computes the next volume step, matching `player::volume::Volume::step`: lowering while muted
/// stays muted at 0 without unmuting, and raising while muted starts from 0.
pub(super) fn plan_step(current: u8, muted: bool, delta: i8) -> VolumeStep {
    if muted && delta < 0 {
        return VolumeStep {
            level: current,
            muted: true,
            display: 0,
            send: false,
        };
    }
    let base = if muted { 0 } else { i16::from(current) };
    let next = base.saturating_add(i16::from(delta)).clamp(0, 100) as u8;
    if muted {
        VolumeStep {
            level: next,
            muted: next == 0,
            display: next,
            send: next > 0,
        }
    } else {
        VolumeStep {
            level: next,
            muted: false,
            display: next,
            send: next != current,
        }
    }
}

pub(super) fn clear_volume_step(inner: &mut Inner) {
    if let Some(task) = inner.volume_task.take() {
        task.abort();
    }
    inner.volume_seq = inner.volume_seq.wrapping_add(1);
    inner.pending_volume = None;
}

/// Preserves the optimistic volume briefly against stale SSE echoes while a step is pending.
pub(super) fn apply_pending_volume(inner: &mut Inner, view: &mut RemoteView) {
    let Some(pending) = inner.pending_volume.as_mut() else {
        return;
    };
    let in_flight = inner.volume_task.is_some();
    let fresh = pending.updated_at.elapsed() < PENDING_VOLUME_TTL;
    if (in_flight || fresh) && (view.volume, view.muted) != (pending.target, pending.muted) {
        pending.rollback = (view.volume, view.muted);
        view.volume = pending.target;
        view.muted = pending.muted;
    } else if !in_flight {
        inner.pending_volume = None;
    }
}

fn rollback_pending(inner: &mut Inner, failed_target: u8) -> Option<super::RemoteControlSnapshot> {
    let pending = inner.pending_volume.as_ref()?;
    if pending.target != failed_target {
        return None;
    }
    let (vol, muted) = pending.rollback;
    inner.pending_volume = None;
    if let Some(view) = inner.snapshot.view.as_mut() {
        view.volume = vol;
        view.muted = muted;
    }
    Some(inner.snapshot.clone())
}

#[cfg(not(target_os = "android"))]
pub(super) fn sync_volume_keys(inner: &mut Inner, _arc: &Arc<Mutex<Inner>>) {
    inner.intercepting_keys = should_intercept_volume_keys(
        inner.volume_keys_enabled,
        inner.visible,
        inner.snapshot.target,
        inner.snapshot.connection,
    );
}

#[cfg(target_os = "android")]
pub(super) fn sync_volume_keys(inner: &mut Inner, arc: &Arc<Mutex<Inner>>) {
    let want = should_intercept_volume_keys(
        inner.volume_keys_enabled,
        inner.visible,
        inner.snapshot.target,
        inner.snapshot.connection,
    );
    inner.intercepting_keys = want;
    if inner.volume_keys_task.is_some() || inner.volume_keys_synced == Some(want) {
        return;
    }
    let shared = Arc::clone(arc);
    inner.volume_keys_task = Some(tauri::async_runtime::spawn(async move {
        loop {
            let target = {
                let Ok(mut guard) = shared.lock() else {
                    return;
                };
                if guard.volume_keys_synced == Some(guard.intercepting_keys) {
                    guard.volume_keys_task = None;
                    return;
                }
                guard.intercepting_keys
            };
            if let Err(e) = tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>(
                "remoteVolumeKeys",
                serde_json::json!({ "active": target }),
            )
            .await
            {
                tracing::warn!("remote volume keys sync failed: {e}");
                if let Ok(mut guard) = shared.lock() {
                    guard.volume_keys_task = None;
                }
                return;
            }
            if let Ok(mut guard) = shared.lock() {
                guard.volume_keys_synced = Some(target);
            }
        }
    }));
}

async fn volume_sender_loop(
    app: AppHandle,
    inner: Arc<Mutex<Inner>>,
    link: Link,
    generation: u64,
    seq: u64,
) {
    loop {
        let target = {
            let Ok(mut guard) = inner.lock() else {
                return;
            };
            if guard.generation != generation
                || guard.volume_seq != seq
                || guard.snapshot.target != PlaybackTarget::Computer
            {
                return;
            }
            match guard.pending_volume.as_mut() {
                Some(pending) if pending.sent != Some(pending.target) => {
                    pending.sent = Some(pending.target);
                    pending.target
                }
                _ => {
                    guard.volume_task = None;
                    return;
                }
            }
        };
        let Ok((path, body)) = RemoteAction::Volume { level: target }.to_request() else {
            if let Ok(mut guard) = inner.lock()
                && guard.volume_seq == seq
            {
                guard.volume_task = None;
            }
            return;
        };
        match link.post_remote_lan(path, body).await {
            Ok(_) => {
                tokio::time::sleep(VOLUME_COALESCE).await;
            }
            Err(err) => {
                let mut should_retry = false;
                let rollback_snap = {
                    let Ok(mut guard) = inner.lock() else {
                        return;
                    };
                    if guard.generation != generation || guard.volume_seq != seq {
                        return;
                    }
                    if !err.is_fatal()
                        && guard
                            .pending_volume
                            .as_ref()
                            .is_some_and(|p| p.target != target)
                    {
                        should_retry = true;
                        None
                    } else {
                        guard.volume_task = None;
                        rollback_pending(&mut guard, target)
                    }
                };
                if let Some(snap) = rollback_snap {
                    let _ = app.emit(EVENT, &snap);
                }
                if err.is_fatal() {
                    set_error(&inner, &app, generation, &err, true).await;
                    return;
                }
                let message = err.message().await;
                tracing::warn!("remote volume step failed: {message}");
                if should_retry {
                    tokio::time::sleep(VOLUME_COALESCE).await;
                    continue;
                }
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Repeat;

    fn view(volume: u8, muted: bool) -> RemoteView {
        RemoteView {
            now: None,
            paused: false,
            loading: false,
            position: 0,
            duration: 0,
            volume,
            muted,
            shuffle: false,
            repeat: Repeat::Off,
            has_previous: false,
            has_next: false,
            manual: Vec::new(),
            upcoming: Vec::new(),
        }
    }

    #[test]
    fn volume_key_interception_requires_enabled_visible_connected_computer() {
        assert!(should_intercept_volume_keys(
            true,
            true,
            PlaybackTarget::Computer,
            RemoteConnection::Connected
        ));
        assert!(!should_intercept_volume_keys(
            false,
            true,
            PlaybackTarget::Computer,
            RemoteConnection::Connected
        ));
        assert!(!should_intercept_volume_keys(
            true,
            false,
            PlaybackTarget::Computer,
            RemoteConnection::Connected
        ));
        assert!(!should_intercept_volume_keys(
            true,
            true,
            PlaybackTarget::Phone,
            RemoteConnection::Connected
        ));
        for conn in [
            RemoteConnection::Disconnected,
            RemoteConnection::Connecting,
            RemoteConnection::Error,
        ] {
            assert!(!should_intercept_volume_keys(
                true,
                true,
                PlaybackTarget::Computer,
                conn
            ));
        }
    }

    #[test]
    fn plan_step_clamps_and_respects_muted_state() {
        assert_eq!(
            plan_step(50, false, 5),
            VolumeStep {
                level: 55,
                muted: false,
                display: 55,
                send: true,
            }
        );
        assert_eq!(
            plan_step(98, false, 5),
            VolumeStep {
                level: 100,
                muted: false,
                display: 100,
                send: true,
            }
        );
        // At 100%, pressing Volume Up keeps HUD feedback without sending a redundant HTTP call.
        assert_eq!(
            plan_step(100, false, 5),
            VolumeStep {
                level: 100,
                muted: false,
                display: 100,
                send: false,
            }
        );
        assert_eq!(
            plan_step(0, false, -5),
            VolumeStep {
                level: 0,
                muted: false,
                display: 0,
                send: false,
            }
        );
        // Muted: lowering never unmutes and sends nothing; raising starts from 0 and unmutes.
        assert_eq!(
            plan_step(60, true, -5),
            VolumeStep {
                level: 60,
                muted: true,
                display: 0,
                send: false,
            }
        );
        assert_eq!(
            plan_step(60, true, 5),
            VolumeStep {
                level: 5,
                muted: false,
                display: 5,
                send: true,
            }
        );
    }

    #[test]
    fn pending_volume_overrides_stale_sse_and_rolls_back_on_failure() {
        let mut inner = Inner::default();
        inner.snapshot.view = Some(view(45, false));
        inner.pending_volume = Some(PendingVolume {
            target: 45,
            muted: false,
            sent: Some(45),
            rollback: (50, false),
            updated_at: Instant::now(),
        });

        let mut stale = view(50, false);
        apply_pending_volume(&mut inner, &mut stale);
        assert_eq!(stale.volume, 45);
        assert!(inner.pending_volume.is_some());

        // Failure on the matching target restores the rollback level on the snapshot view.
        let snap = rollback_pending(&mut inner, 45).unwrap();
        assert_eq!(snap.view.unwrap().volume, 50);
        assert!(inner.pending_volume.is_none());

        // Expired pending volume is cleared once SSE delivers an update.
        inner.pending_volume = Some(PendingVolume {
            target: 40,
            muted: false,
            sent: Some(40),
            rollback: (50, false),
            updated_at: Instant::now() - PENDING_VOLUME_TTL - Duration::from_millis(10),
        });
        let mut fresh = view(50, false);
        apply_pending_volume(&mut inner, &mut fresh);
        assert_eq!(fresh.volume, 50);
        assert!(inner.pending_volume.is_none());
    }
}
