//! Library export (gitea#330), desktop only: reads the lists, writes the files
//! in `Documents/Seaglass/export-<UTC date>/` and opens that folder. No "Save as"
//! dialog: it would need `tauri-plugin-dialog` (see `docs/interface.md`).
//!
//! Playlists are read one by one, with the `library-export` event (`done`/`total`)
//! after each one; `cancel_library_export` stops reading before the next one.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use super::play_history::{REWRITE_LOCK, now_ms};
use super::settings::pins::is_uuid;
use super::{AppState, CmdResult, err};
use crate::export::history::HistoryFileError;
use crate::export::{self, Library, PlaylistExport};
use crate::i18n::{tr, trf};
use crate::store::{PlayBatch, Restored, Store};
use crate::utc::Utc;

const PROGRESS_EVENT: &str = "library-export";

/// One export at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../src/lib/bindings/",
        rename = "LibraryExportProgress"
    )
)]
struct Progress {
    done: usize,
    total: usize,
}

/// Result shown to the user.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../src/lib/bindings/",
        rename = "LibraryExportReport"
    )
)]
pub struct ExportReport {
    /// Folder written (already open in the file explorer).
    pub dir: String,
    pub tracks: usize,
    pub albums: usize,
    pub artists: usize,
    pub playlists: usize,
    /// Plays of the listening history (#346).
    pub plays: usize,
    /// Titles of unreadable playlists (deleted, unavailable), left aside.
    pub failed: Vec<String>,
    /// At least one list, or the tracks of a playlist, is cut at the loading cap.
    pub truncated: bool,
}

/// Resets `RUNNING` to false whatever happens.
struct RunGuard;

impl Drop for RunGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn export_library(app: AppHandle, state: State<'_, AppState>) -> CmdResult<ExportReport> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err(tr(
            "Un export est déjà en cours",
            "An export is already running",
        )
        .into());
    }
    let _guard = RunGuard;
    CANCELLED.store(false, Ordering::SeqCst);

    // First: it takes no time, and a history that cannot be read must not go unnoticed at the end
    // of a long export.
    let history = match state.store.clone() {
        Some(store) => tauri::async_runtime::spawn_blocking(move || store.every_play())
            .await
            .map_err(err)?
            .map_err(err)?,
        None => PlayBatch::default(),
    };
    let tidal = &state.tidal;
    let (tracks, albums, artists, playlists) = tokio::try_join!(
        tidal.favorite_tracks(),
        tidal.favorite_albums(),
        tidal.favorite_artists(),
        tidal.library_playlists(),
    )
    .map_err(err)?;

    let total = playlists.items.len();
    let mut exported = Vec::with_capacity(total);
    let mut failed = Vec::new();
    let mut cut = false;
    emit(&app, 0, total);
    for (i, summary) in playlists.items.into_iter().enumerate() {
        if CANCELLED.load(Ordering::SeqCst) {
            return Err(tr("Export annulé", "Export cancelled").into());
        }
        match tidal.playlist_tracks(&summary.uuid).await {
            Ok((tracks, truncated)) => {
                cut |= truncated;
                exported.push(PlaylistExport { summary, tracks });
            }
            // Not this playlist's fault (#534): the others would fail too, one timeout after the
            // other, and the export would look complete without them.
            Err(e) if e.is_unanswered() => return Err(err(e)),
            Err(e) => {
                tracing::warn!("export: playlist {} unreadable: {e}", summary.uuid);
                failed.push(summary.title);
            }
        }
        emit(&app, i + 1, total);
    }

    let library = Library {
        tracks,
        albums,
        artists,
        playlists: exported,
    };
    let report_counts = (
        library.tracks.items.len(),
        library.albums.items.len(),
        library.artists.items.len(),
        library.playlists.len(),
        library.tracks.truncated
            || library.albums.truncated
            || library.artists.truncated
            || playlists.truncated
            || cut,
    );

    let now = Utc::now();
    let documents = app.path().document_dir().map_err(err)?;
    let dir = documents.join("Seaglass").join(format!(
        "export-{}-{:02}{:02}{:02}",
        now.date(),
        now.hour,
        now.minute,
        now.second
    ));
    let target = dir.clone();
    let plays = history.plays.len();
    tokio::task::spawn_blocking(move || {
        let mut files = export::files(&library, now)?;
        // No file rather than an empty one: nothing was ever played, or it was cleared.
        if !history.plays.is_empty() {
            files.extend(export::history::files(&history, now)?);
        }
        write_all(&target, &files)
    })
    .await
    .map_err(err)?
    .map_err(|e| {
        trf!(
            "Écriture de l'export impossible : {e}",
            "Could not write the export: {e}"
        )
    })?;

    if let Err(e) = app.opener().open_path(dir.to_string_lossy(), None::<&str>) {
        tracing::warn!("export: could not open the folder: {e}");
    }
    let (tracks, albums, artists, playlists, truncated) = report_counts;
    Ok(ExportReport {
        dir: dir.to_string_lossy().into_owned(),
        tracks,
        albums,
        artists,
        playlists,
        plays,
        failed,
        truncated,
    })
}

/// Stops the running export before the next playlist.
#[tauri::command]
pub fn cancel_library_export() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Result of an import, shown to the user.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct HistoryImport {
    pub added: usize,
    /// Already here.
    pub known: usize,
    /// Older than all those the history keeps: it was full.
    pub too_old: usize,
    /// Left out: unreadable, or an impossible date or duration.
    pub invalid: usize,
}

/// Puts back the listening history of an export (#346): `text` is the content of its
/// `listening-history.json`, chosen in the page.
#[tauri::command]
pub async fn import_play_history(
    state: State<'_, AppState>,
    text: String,
) -> CmdResult<HistoryImport> {
    let Some(store) = state.store.clone() else {
        return Err(tr(
            "Historique d'écoute indisponible",
            "Listening history unavailable",
        )
        .into());
    };
    let _guard = REWRITE_LOCK.lock().await;
    let imported = tauri::async_runtime::spawn_blocking(move || import(&store, &text))
        .await
        .map_err(err)??;
    if imported.added > 0 {
        super::play_stats::allow_backfill();
    }
    Ok(imported)
}

fn import(store: &Store, text: &str) -> CmdResult<HistoryImport> {
    let found = export::history::read(text, now_ms(), is_uuid).map_err(|e| match e {
        HistoryFileError::Unknown => tr(
            "Ce fichier n'est pas un historique d'écoute de Seaglass : choisissez « listening-history.json » dans le dossier d'un export",
            "This file is not a Seaglass listening history: choose “listening-history.json” in the folder of an export",
        ),
        HistoryFileError::Newer(_) => tr(
            "Cet historique vient d'une version plus récente de Seaglass : mettez l'app à jour",
            "This history comes from a newer version of Seaglass: update the app",
        ),
        HistoryFileError::TooLarge => tr(
            "Fichier trop volumineux pour un historique d'écoute",
            "File too large for a listening history",
        ),
    })?;
    let valid = found.history.plays.len();
    let Restored { added, too_old } = store.restore_plays(found.history).map_err(err)?;
    tracing::info!("listening history imported: {added} added out of {valid}, {too_old} too old");
    Ok(HistoryImport {
        added,
        known: valid - added - too_old + found.duplicates,
        too_old: too_old + found.too_old,
        invalid: found.invalid,
    })
}

fn emit(app: &AppHandle, done: usize, total: usize) {
    if let Err(e) = app.emit(PROGRESS_EVENT, Progress { done, total }) {
        tracing::warn!("event {PROGRESS_EVENT} not emitted: {e}");
    }
}

fn write_all(dir: &Path, files: &[export::File]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for file in files {
        std::fs::write(dir.join(&file.name), &file.content)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

    #[test]
    fn an_import_says_what_became_of_every_play() {
        let play = |track: u64, at: i64| {
            format!(r#"{{ "device": "{DEVICE}", "trackId": {track}, "playedAt": {at} }}"#)
        };
        let text = format!(
            r#"{{ "format": 1, "plays": [{}, {}, {}, {}, {{ "trackId": "?" }}] }}"#,
            play(1, 1_000),
            play(2, 2_000),
            // The same play twice, then one from before 1970.
            play(2, 2_000),
            play(3, -1),
        );
        let store = Store::in_memory().unwrap();
        let first = import(&store, &text).unwrap();
        assert_eq!(
            first,
            HistoryImport {
                added: 2,
                known: 1,
                too_old: 0,
                invalid: 2
            }
        );
        let again = import(&store, &text).unwrap();
        assert_eq!((again.added, again.known), (0, 3));
        assert!(import(&store, "[]").is_err());
    }
}
