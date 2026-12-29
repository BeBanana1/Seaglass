//! "Clean up" a user's playlist or their liked tracks (gitea#382): report, then
//! changes chosen by the user, and their undo.

use tauri::{AppHandle, State};

use super::catalog::check_playlist_uuid;
use super::collection::{MAX_ADD, emit_likes};
use super::{AppState, CmdResult, err};
use crate::i18n::trf;
use crate::tidal::models::{CleanupReport, ListOp, ListOpsResult, ListPlan};

const MAX_OP_INDEX: usize = 100_000;

fn check_plan(plan: &ListPlan) -> CmdResult<()> {
    check_ops(&plan.ops)?;
    if let Some(unsure) = &plan.unsure {
        for ops in [&unsure.sent, &unsure.if_made, &unsure.if_not] {
            check_ops(ops)?;
        }
    }
    Ok(())
}

fn check_ops(ops: &[ListOp]) -> CmdResult<()> {
    if ops.len() > MAX_ADD {
        return Err(trf!(
            "{MAX_ADD} modifications au plus",
            "at most {MAX_ADD} changes"
        ));
    }
    let bad_index = ops.iter().any(|op| match *op {
        ListOp::Remove { index, .. }
        | ListOp::Insert { index, .. }
        | ListOp::Replace { index, .. } => index >= MAX_OP_INDEX,
    });
    if bad_index {
        return Err(trf!(
            "position au-delà de {MAX_OP_INDEX}",
            "position exceeds {MAX_OP_INDEX}"
        ));
    }
    Ok(())
}

/// Duplicates and unavailable tracks of one of your playlists, with their replacements.
#[tauri::command]
pub async fn playlist_cleanup(
    state: State<'_, AppState>,
    uuid: String,
) -> CmdResult<CleanupReport> {
    check_playlist_uuid(&uuid)?;
    state.tidal.playlist_cleanup(&uuid).await.map_err(err)
}

/// Applies the chosen changes (positions in the report). Also returns what is needed to undo.
#[tauri::command]
pub async fn clean_playlist(
    state: State<'_, AppState>,
    uuid: String,
    ops: Vec<ListOp>,
) -> CmdResult<ListOpsResult> {
    check_playlist_uuid(&uuid)?;
    check_ops(&ops)?;
    super::snapshots::forget_playlist(&state, &uuid);
    state.tidal.clean_playlist(&uuid, ops).await.map_err(err)
}

/// Undoes a cleanup or the removal of several tracks: `plan` = their `undo`, or the `rest` of an
/// undo stopped by an error.
#[tauri::command]
pub async fn undo_playlist_cleanup(
    state: State<'_, AppState>,
    uuid: String,
    plan: ListPlan,
) -> CmdResult<ListOpsResult> {
    check_playlist_uuid(&uuid)?;
    check_plan(&plan)?;
    super::snapshots::forget_playlist(&state, &uuid);
    Ok(state.tidal.apply_playlist_plan(&uuid, plan).await)
}

/// Duplicates and unavailable tracks of the liked tracks.
#[tauri::command]
pub async fn liked_cleanup(state: State<'_, AppState>) -> CmdResult<CleanupReport> {
    state.tidal.liked_cleanup().await.map_err(err)
}

/// Applies changes to the liked tracks (or undoes them: order does not matter there).
#[tauri::command]
pub async fn clean_liked(
    app: AppHandle,
    state: State<'_, AppState>,
    ops: Vec<ListOp>,
) -> CmdResult<ListOpsResult> {
    check_ops(&ops)?;
    let result = state.tidal.apply_liked_ops(&ops).await;
    if result.applied > 0 {
        emit_likes(&app, &state).await;
    }
    Ok(result)
}
