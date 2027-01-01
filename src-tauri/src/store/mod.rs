//! SQLite persistence: queue, playback position, settings and metadata of the queued
//! tracks; copies of displayed lists (`snapshots`, gitea#181); listening history (`plays`,
//! gitea#202), its statistics (`stats`, gitea#326) and smart playlists (`smart`, gitea#383), the month and
//! year recap (`recap`, gitea#417) and its exchange with another device (`sync`, gitea#430);
//! Scrobble send queue (`scrobbles`, gitea#431, #154); TIDAL play log send queue (`playlogs`,
//! #34).
//!
//! The `tracks` table only holds the tracks referenced by the saved queue: each save of
//! the queue writes only the missing tracks and deletes those no longer referenced, in the
//! same transaction (gitea#90). The set of present ids is kept in memory under the same lock as
//! the connection, and updated only after the commit.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::player::queue::Queue;
use crate::player::volume::Volume;
use crate::tidal::models::{Track, TrackId};

mod account;
mod fields;
mod formats;
mod moments;
mod playlogs;
mod plays;
mod recap;
mod scrobbles;
mod smart;
mod smart_rules;
mod snapshots;
mod stats;
pub(crate) mod sync;

pub use formats::{AudioTotals, PlayFormat};
pub use moments::Moments;
#[cfg(desktop)]
pub use plays::MAX_PLAYS;
pub use plays::Play;
pub use recap::{CivilPeriod, Habits};
pub use smart::SmartList;
pub use smart_rules::{
    CustomSmartList, CustomSmartListInput, PlayCountOp, SmartPeriod, SmartPreset, SmartRule,
    SmartRuleError, SmartSort, TrackPlaySummary, is_custom_smart_id, presets as smart_list_presets,
};
pub use snapshots::SnapshotLimit;
pub use stats::{CountedTrack, Span, TopArtist};
pub use sync::{BATCH as SYNC_BATCH, PlayBatch, SyncState};
#[cfg(desktop)]
pub use sync::{Restored, SyncPlay};

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = NORMAL;
    CREATE TABLE IF NOT EXISTS kv (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS tracks (
        id   INTEGER PRIMARY KEY,
        json TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS snapshots (
        key     TEXT PRIMARY KEY,
        used_at INTEGER NOT NULL,
        size    INTEGER NOT NULL,
        json    TEXT NOT NULL
    );
";

const KEY_QUEUE: &str = "player.queue";
const KEY_POSITION: &str = "player.position";
const KEY_VOLUME: &str = "player.volume";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("SQLite : {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON : {0}")]
    Json(#[from] serde_json::Error),
    #[error(
        "{}",
        crate::i18n::tr("verrou de la base empoisonné", "database lock poisoned")
    )]
    Poisoned,
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPlayer {
    pub queue: Queue,
    pub position: f64,
    pub tracks: Vec<Track>,
}

struct Db {
    conn: Connection,
    /// Ids in the `tracks` table.
    saved: HashSet<u64>,
}

pub struct Store {
    db: Mutex<Db>,
    /// JSON values of `kv` already read (`None`: not in the database). A lock apart from
    /// the connection's: reading a setting again never waits for a queue save. Only
    /// changed under the `db` lock, to keep to the order of the writes.
    settings: Mutex<HashMap<String, Option<String>>>,
    /// Times the copies of the lists were cleared (`snapshots`). Only changed under the `db` lock.
    snapshot_generation: AtomicU64,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub(crate) fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA busy_timeout = 5000;")?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(plays::SCHEMA)?;
        plays::migrate(&conn)?;
        formats::migrate(&conn)?;
        conn.execute_batch(scrobbles::SCHEMA)?;
        scrobbles::migrate(&conn)?;
        conn.execute_batch(playlogs::SCHEMA)?;
        conn.execute_batch(smart_rules::SCHEMA)?;
        let saved = conn
            .prepare("SELECT id FROM tracks")?
            .query_map([], |r| r.get::<_, i64>(0))?
            .map(|id| id.map(|id| id as u64))
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            db: Mutex::new(Db { conn, saved }),
            settings: Mutex::default(),
            snapshot_generation: AtomicU64::new(0),
        })
    }

    /// Saves the position, and the queue if given. `lookup` gives the metadata of the
    /// tracks to add to the table: it is only called for referenced tracks that are not
    /// there yet (an unknown track is tried again at the next save). Tracks that are no
    /// longer referenced are deleted.
    pub fn save_player(
        &self,
        queue: Option<&Queue>,
        position: f64,
        lookup: impl FnOnce(&[TrackId]) -> Vec<Track>,
    ) -> Result<()> {
        let mut db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let Db { conn, saved } = &mut *db;
        let tx = conn.transaction()?;
        let upsert = "INSERT INTO kv (key, value) VALUES (?1, ?2)
                      ON CONFLICT(key) DO UPDATE SET value = excluded.value";
        tx.execute(upsert, params![KEY_POSITION, position.to_string()])?;
        let mut added = Vec::new();
        let mut stale = Vec::new();
        if let Some(queue) = queue {
            tx.execute(upsert, params![KEY_QUEUE, serde_json::to_string(queue)?])?;
            let referenced = queue.referenced_ids();
            let missing: Vec<TrackId> = referenced
                .iter()
                .copied()
                .filter(|id| !saved.contains(&id.0))
                .collect();
            let tracks = if missing.is_empty() {
                Vec::new()
            } else {
                lookup(&missing)
            };
            let mut insert = tx.prepare(
                "INSERT INTO tracks (id, json) VALUES (?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            )?;
            for t in &tracks {
                insert.execute(params![t.id.0 as i64, serde_json::to_string(t)?])?;
                added.push(t.id.0);
            }
            let referenced: HashSet<u64> = referenced.iter().map(|id| id.0).collect();
            stale.extend(saved.iter().copied().filter(|id| !referenced.contains(id)));
            let mut delete = tx.prepare("DELETE FROM tracks WHERE id = ?1")?;
            for id in &stale {
                delete.execute([*id as i64])?;
            }
        }
        tx.commit()?;
        for id in stale {
            saved.remove(&id);
        }
        saved.extend(added);
        if let Ok(mut settings) = self.settings.lock() {
            settings.remove(KEY_POSITION);
            settings.remove(KEY_QUEUE);
        }
        Ok(())
    }

    /// Nothing was ever saved here: first launch on this device.
    pub fn is_new(&self) -> Result<bool> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        Ok(db
            .conn
            .query_row("SELECT NOT EXISTS (SELECT 1 FROM kv)", [], |r| r.get(0))?)
    }

    /// JSON value of a setting (`None` if it was never saved). Read once from the
    /// database, then from memory.
    pub fn get_setting<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let json = self.setting_json(key)?;
        Ok(json.map(|j| serde_json::from_str(&j)).transpose()?)
    }

    fn setting_json(&self, key: &str) -> Result<Option<String>> {
        let cached = self
            .settings
            .lock()
            .map_err(|_| StoreError::Poisoned)?
            .get(key)
            .cloned();
        Ok(match cached {
            Some(json) => json,
            None => {
                let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
                let json: Option<String> = db
                    .conn
                    .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
                    .optional()?;
                self.settings
                    .lock()
                    .map_err(|_| StoreError::Poisoned)?
                    .insert(key.to_owned(), json.clone());
                json
            }
        })
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        db.conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )?;
        self.settings
            .lock()
            .map_err(|_| StoreError::Poisoned)?
            .insert(key.to_owned(), Some(json));
        Ok(())
    }

    /// Reads `key`, or atomically initializes and stores `make()` under the database lock.
    pub fn get_or_init_setting<T: Serialize + serde::de::DeserializeOwned>(
        &self,
        key: &str,
        make: impl FnOnce() -> T,
    ) -> Result<T> {
        if let Some(existing) = self.get_setting::<T>(key)? {
            return Ok(existing);
        }
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let existing: Option<String> = db
            .conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        if let Some(json) = existing {
            self.settings
                .lock()
                .map_err(|_| StoreError::Poisoned)?
                .insert(key.to_owned(), Some(json.clone()));
            return Ok(serde_json::from_str(&json)?);
        }
        let value = make();
        let json = serde_json::to_string(&value)?;
        db.conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )?;
        self.settings
            .lock()
            .map_err(|_| StoreError::Poisoned)?
            .insert(key.to_owned(), Some(json));
        Ok(value)
    }

    /// Saved volume, brought back within the limits (`None` if it was never set).
    pub fn load_volume(&self) -> Result<Option<Volume>> {
        Ok(self
            .get_setting::<Volume>(KEY_VOLUME)?
            .map(Volume::sanitized))
    }

    pub fn save_volume(&self, volume: Volume) -> Result<()> {
        self.set_setting(KEY_VOLUME, &volume)
    }

    pub fn load_player(&self) -> Result<Option<SavedPlayer>> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let conn = &db.conn;
        let get = |key: &str| -> Result<Option<String>> {
            Ok(conn
                .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
                .optional()?)
        };
        let Some(queue_json) = get(KEY_QUEUE)? else {
            return Ok(None);
        };
        let mut queue: Queue = match serde_json::from_str(&queue_json) {
            Ok(q) => q,
            Err(e) => {
                tracing::warn!("corrupt saved queue, ignoring: {e}");
                return Ok(None);
            }
        };
        if !queue.sanitize_restored() {
            tracing::warn!("inconsistent saved queue, ignoring");
            return Ok(None);
        }
        let position = get(KEY_POSITION)?
            .and_then(|p| p.parse::<f64>().ok())
            .filter(|p| p.is_finite() && *p >= 0.0)
            .unwrap_or(0.0);

        let ids = queue.referenced_ids();
        let mut tracks = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(500) {
            let placeholders = std::iter::repeat_n("?", chunk.len())
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!("SELECT id, json FROM tracks WHERE id IN ({placeholders})");
            let mut stmt = conn.prepare(&sql)?;
            let params = rusqlite::params_from_iter(chunk.iter().map(|id| id.0 as i64));
            let rows = stmt.query_map(params, |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (id, json) = row?;
                match serde_json::from_str::<Track>(&json) {
                    Ok(track) => tracks.push(track),
                    Err(e) => tracing::warn!("corrupt cached track {id}, skipping: {e}"),
                }
            }
        }
        Ok(Some(SavedPlayer {
            queue,
            position,
            tracks,
        }))
    }
}

#[cfg(test)]
mod tests;
