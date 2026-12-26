//! Last copies of the lists shown (gitea#181): playlist pages and library tabs, kept from one
//! launch to the next to be shown at once, then revalidated or read again by the caller.
//!
//! One row per key (`playlist:<uuid>`, `library:<tab>`), as JSON. `used_at` is a logical
//! clock (the largest + 1), updated on write as on read: it orders the copies for pruning,
//! without depending on the system's time.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Result, Store, StoreError};

/// Limits of a group of copies with the same prefix.
#[derive(Debug, Clone, Copy)]
pub struct SnapshotLimit {
    pub prefix: &'static str,
    /// Most copies kept.
    pub count: usize,
    /// Largest sum of sizes (`size`, in tracks) kept; the most recent is always kept, even
    /// if it alone goes over the limit.
    pub size: usize,
}

const NEXT_CLOCK: &str = "(SELECT COALESCE(MAX(used_at), 0) + 1 FROM snapshots)";

impl Store {
    /// Copy kept under `key`. An unreadable copy (another version's format) is erased and
    /// gives `None`.
    pub fn get_snapshot<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let json: Option<String> = {
            let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
            let json = db
                .conn
                .query_row("SELECT json FROM snapshots WHERE key = ?1", [key], |r| {
                    r.get(0)
                })
                .optional()?;
            if json.is_some() {
                db.conn.execute(
                    &format!("UPDATE snapshots SET used_at = {NEXT_CLOCK} WHERE key = ?1"),
                    [key],
                )?;
            }
            json
        };
        let Some(json) = json else {
            return Ok(None);
        };
        match serde_json::from_str(&json) {
            Ok(value) => Ok(Some(value)),
            Err(e) => {
                tracing::warn!("copy {key} unreadable, erased: {e}");
                self.remove_snapshot(key)?;
                Ok(None)
            }
        }
    }

    /// To read before asking for a list, then passed to `put_snapshot`: changes when the copies
    /// are cleared.
    pub fn snapshot_generation(&self) -> u64 {
        self.snapshot_generation.load(Ordering::SeqCst)
    }

    /// Saves the copy (`size`: number of tracks, for `limit`), then prunes the group of
    /// `limit` if given. Does nothing if the copies were cleared since `generation`: writes are
    /// not awaited, and the list may be a former account's (#349).
    pub fn put_snapshot<T: Serialize>(
        &self,
        key: &str,
        value: &T,
        size: usize,
        limit: Option<SnapshotLimit>,
        generation: u64,
    ) -> Result<()> {
        // Serialized before taking the lock: a long list is a few MB.
        let json = serde_json::to_string(value)?;
        let mut db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        if self.snapshot_generation() != generation {
            return Ok(());
        }
        let tx = db.conn.transaction()?;
        tx.execute(
            &format!(
                "INSERT INTO snapshots (key, used_at, size, json) VALUES (?1, {NEXT_CLOCK}, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET used_at = excluded.used_at,
                     size = excluded.size, json = excluded.json"
            ),
            params![key, size as i64, json],
        )?;
        if let Some(limit) = limit {
            let rows: Vec<(String, i64)> = tx
                .prepare(
                    "SELECT key, size FROM snapshots WHERE substr(key, 1, ?1) = ?2
                     ORDER BY used_at DESC",
                )?
                .query_map(params![limit.prefix.len() as i64, limit.prefix], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let sizes: Vec<usize> = rows.iter().map(|(_, s)| (*s).max(0) as usize).collect();
            let keep = kept(&sizes, limit);
            let mut delete = tx.prepare("DELETE FROM snapshots WHERE key = ?1")?;
            for (key, _) in &rows[keep..] {
                delete.execute([key])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Sizes of the copies whose key starts with `prefix`, without reading them (#328).
    pub fn snapshot_sizes(&self, prefix: &str) -> Result<HashMap<String, usize>> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let sizes = db
            .conn
            .prepare("SELECT key, size FROM snapshots WHERE substr(key, 1, ?1) = ?2")?
            .query_map(params![prefix.len() as i64, prefix], |r| {
                Ok((r.get(0)?, r.get::<_, i64>(1)?.max(0) as usize))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(sizes)
    }

    pub fn remove_snapshot(&self, key: &str) -> Result<()> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        db.conn
            .execute("DELETE FROM snapshots WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Account change: the copies describe the former account's library.
    pub fn clear_snapshots(&self) -> Result<()> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        // Under the lock, and even if the deletion fails: no older list is written from here on.
        self.snapshot_generation.fetch_add(1, Ordering::SeqCst);
        db.conn.execute("DELETE FROM snapshots", [])?;
        Ok(())
    }
}

/// Number of copies kept, starting from the most recent (`sizes` in that order).
fn kept(sizes: &[usize], limit: SnapshotLimit) -> usize {
    let mut total = 0;
    sizes
        .iter()
        .take(limit.count)
        .position(|size| {
            total += size;
            total > limit.size
        })
        .map_or(sizes.len().min(limit.count), |i| i.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: SnapshotLimit = SnapshotLimit {
        prefix: "p:",
        count: 3,
        size: 10,
    };

    fn keys(store: &Store) -> Vec<String> {
        let db = store.db.lock().unwrap();
        let mut stmt = db
            .conn
            .prepare("SELECT key FROM snapshots ORDER BY used_at DESC")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn round_trip_and_remove() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.get_snapshot::<Vec<u32>>("a").unwrap(), None);
        store.put_snapshot("a", &vec![1u32, 2], 2, None, 0).unwrap();
        store.put_snapshot("a", &vec![3u32], 1, None, 0).unwrap();
        assert_eq!(store.get_snapshot::<Vec<u32>>("a").unwrap(), Some(vec![3]));
        store.remove_snapshot("a").unwrap();
        assert_eq!(store.get_snapshot::<Vec<u32>>("a").unwrap(), None);
    }

    #[test]
    fn sizes_of_a_group_leave_the_copies_alone() {
        let store = Store::in_memory().unwrap();
        store.put_snapshot("p:a", &"a", 3, None, 0).unwrap();
        store.put_snapshot("q:c", &"c", 9, None, 0).unwrap();
        store.put_snapshot("p:b", &"b", 0, None, 0).unwrap();
        let before = keys(&store);
        let sizes = store.snapshot_sizes("p:").unwrap();
        assert_eq!(sizes, HashMap::from([("p:a".into(), 3), ("p:b".into(), 0)]));
        assert_eq!(keys(&store), before);
    }

    #[test]
    fn unreadable_copy_is_dropped() {
        let store = Store::in_memory().unwrap();
        store.put_snapshot("a", &"text", 1, None, 0).unwrap();
        assert_eq!(store.get_snapshot::<Vec<u32>>("a").unwrap(), None);
        assert!(keys(&store).is_empty());
    }

    #[test]
    fn pruned_by_count_keeping_recently_read() {
        let store = Store::in_memory().unwrap();
        for k in ["p:1", "p:2", "p:3"] {
            store.put_snapshot(k, &0, 1, Some(LIMIT), 0).unwrap();
        }
        // Once read, the oldest moves back to the front.
        store.get_snapshot::<i32>("p:1").unwrap();
        store.put_snapshot("other", &0, 100, None, 0).unwrap();
        store.put_snapshot("p:4", &0, 1, Some(LIMIT), 0).unwrap();
        assert_eq!(keys(&store), ["p:4", "other", "p:1", "p:3"]);
    }

    #[test]
    fn pruned_by_size_keeping_the_latest() {
        let store = Store::in_memory().unwrap();
        store.put_snapshot("p:a", &0, 5, Some(LIMIT), 0).unwrap();
        store.put_snapshot("p:b", &0, 5, Some(LIMIT), 0).unwrap();
        store.put_snapshot("p:c", &0, 1, Some(LIMIT), 0).unwrap();
        assert_eq!(keys(&store), ["p:c", "p:b"]);
        store
            .put_snapshot("p:huge", &0, 50, Some(LIMIT), 0)
            .unwrap();
        assert_eq!(keys(&store), ["p:huge"]);
    }

    #[test]
    fn a_list_asked_before_a_clear_is_not_written_after_it() {
        let store = Store::in_memory().unwrap();
        let before = store.snapshot_generation();
        store.clear_snapshots().unwrap();
        store
            .put_snapshot("home", &"former", 1, None, before)
            .unwrap();
        assert_eq!(store.get_snapshot::<String>("home").unwrap(), None);
        let now = store.snapshot_generation();
        store.put_snapshot("home", &"new", 1, None, now).unwrap();
        let kept: Option<String> = store.get_snapshot("home").unwrap();
        assert_eq!(kept.as_deref(), Some("new"));
    }

    #[test]
    fn clear_forgets_everything() {
        let store = Store::in_memory().unwrap();
        store.put_snapshot("p:a", &0, 1, Some(LIMIT), 0).unwrap();
        store
            .put_snapshot("library:tracks", &0, 1, None, 0)
            .unwrap();
        store.clear_snapshots().unwrap();
        assert!(keys(&store).is_empty());
    }
}
