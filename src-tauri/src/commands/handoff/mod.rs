//! Linked computer and playback handoff (gitea#414), phone side: "Resume here", "Continue on
//! the PC", remote control of the PC (#176) and history sync (gitea#430). Linking it is in
//! `link.rs`.

pub mod link;

use tauri::{AppHandle, State};

use super::{AppState, CmdResult};
use crate::handoff::remote::{
    PlaybackTarget, RemoteAction, RemoteControlSnapshot, RemoteControlState,
};
use crate::handoff::{self, Link, LinkInfo};
use crate::i18n::tr;

async fn linked() -> CmdResult<Link> {
    handoff::load()
        .await?
        .ok_or_else(|| tr("aucun ordinateur lié", "no linked computer").to_owned())
}

/// Linked computer, or `null`.
#[tauri::command]
pub async fn linked_computer(state: State<'_, AppState>) -> CmdResult<Option<LinkInfo>> {
    let Some(link) = handoff::load().await? else {
        return Ok(None);
    };
    let info = link.here().info();
    let synced_at = match state.store.clone() {
        Some(store) => {
            let host = info.host.clone();
            tokio::task::spawn_blocking(move || {
                // The computer may have been followed to another address (#388).
                link::save_last_host(&store, &host);
                store.sync_state()
            })
            .await
            .ok()
            .and_then(Result::ok)
            .and_then(|s| s.synced_at)
        }
        None => None,
    };
    Ok(Some(LinkInfo { synced_at, ..info }))
}

/// Forgets the linked computer.
#[tauri::command]
pub async fn unlink_computer(
    app: AppHandle,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    handoff::clear().await?;
    remote.select_phone(&app);
    Ok(())
}

/// "Resume here": the linked computer's playback moves to this device.
#[tauri::command]
pub async fn handoff_pull(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    let link = linked().await?;
    handoff::local_network::ask(&app).await;
    handoff::pull(&link, &state.player).await?;
    remote.select_phone(&app);
    handoff::history::spawn(&app, None);
    Ok(())
}

/// "Continue on the computer": playback from here moves to the linked computer.
#[tauri::command]
pub async fn handoff_push(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    let link = linked().await?;
    handoff::local_network::ask(&app).await;
    let via_lan = handoff::push(&link, &state.player).await?;
    if via_lan && let Ok(view) = link.fetch_remote_view_lan().await {
        remote.select_computer(&app, link, Some(view));
    }
    handoff::history::spawn(&app, None);
    Ok(())
}

/// Active playback target and mirrored PC state (#176).
#[tauri::command]
pub async fn remote_control_state(
    remote: State<'_, RemoteControlState>,
) -> CmdResult<RemoteControlSnapshot> {
    Ok(remote.snapshot())
}

/// Switches the active playback target between this phone and the linked computer (#176).
#[tauri::command]
pub async fn set_playback_target(
    app: AppHandle,
    target: PlaybackTarget,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<RemoteControlSnapshot> {
    match target {
        PlaybackTarget::Phone => Ok(remote.select_phone(&app)),
        PlaybackTarget::Computer => {
            let link = linked().await?;
            handoff::local_network::ask(&app).await;
            Ok(remote.select_computer(&app, link, None))
        }
    }
}

/// Suspends or resumes the background SSE connection to the PC when the app goes hidden (#176).
#[tauri::command]
pub async fn set_remote_visible(
    app: AppHandle,
    visible: bool,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    remote.set_visible(&app, visible);
    Ok(())
}

/// Sends a playback or queue control command to the linked computer over the local network (#176).
#[tauri::command]
pub async fn remote_control_action(
    app: AppHandle,
    action: RemoteAction,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    remote.send_action(&app, action).await
}

/// Syncs the listening history with the linked computer (gitea#430): `force` for the
/// Settings button, otherwise nothing if the last sync is very recent (opening the
/// statistics). Date of the last successful sync, `null` without a linked computer.
#[tauri::command]
pub async fn sync_history(app: AppHandle, force: bool) -> CmdResult<Option<i64>> {
    handoff::history::sync_now(&app, force).await
}
