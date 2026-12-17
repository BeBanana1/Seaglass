//! Queue of plays to send to scrobbling services (ListenBrainz gitea#431, Last.fm #154): each
//! play counted here, ready to go (the service's JSON payload, timestamp included), waiting
//! for the network or for the service to be available. Only plays made on this device go in:
//! those received from another device (gitea#430) go through `plays` without ever being queued.

use rusqlite::{Connection, params};

use super::{Result, Store, StoreError};

/// Most waiting plays per service: beyond that, the oldest for that service are dropped.
pub const MAX_SCROBBLES: i64 = 10_000;

pub(super) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS scrobbles (
        id      INTEGER PRIMARY KEY AUTOINCREMENT,
        service TEXT NOT NULL DEFAULT 'listenbrainz',
        listen  TEXT NOT NULL
    );
";

/// Adds the `service` column to databases created before Last.fm (#154), keeping already
/// queued ListenBrainz plays under `'listenbrainz'`.
pub(super) fn migrate(conn: &Connection) -> Result<()> {
    let has_service: bool = conn.query_row(
        "SELECT COUNT(*) > 0 FROM pragma_table_info('scrobbles') WHERE name = 'service'",
        [],
        |r| r.get(0),
    )?;
    if !has_service {
        conn.execute_batch(
            "ALTER TABLE scrobbles ADD COLUMN service TEXT NOT NULL DEFAULT 'listenbrainz';",
        )?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS scrobbles_service_id ON scrobbles (service, id);",
    )?;
    Ok(())
}

/// A waiting play: its id in the queue and its JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct Scrobble {
    pub id: i64,
    pub listen: String,
}

impl Store {
    /// Queues a play for `service`, dropping the oldest for that service beyond
    /// `MAX_SCROBBLES`.
    pub fn queue_scrobble(&self, service: &str, listen: &str) -> Result<()> {
        let mut db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let tx = db.conn.transaction()?;
        tx.execute(
            "INSERT INTO scrobbles (service, listen) VALUES (?1, ?2)",
            params![service, listen],
        )?;
        tx.execute(
            "DELETE FROM scrobbles
             WHERE service = ?1
               AND id <= COALESCE(
                   (SELECT id FROM scrobbles WHERE service = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2),
                   -1
               )",
            params![service, MAX_SCROBBLES],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The `limit` oldest plays queued for `service`.
    pub fn pending_scrobbles(&self, service: &str, limit: usize) -> Result<Vec<Scrobble>> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let mut stmt = db
            .conn
            .prepare("SELECT id, listen FROM scrobbles WHERE service = ?1 ORDER BY id LIMIT ?2")?;
        let rows = stmt.query_map(params![service, limit as i64], |r| {
            Ok(Scrobble {
                id: r.get(0)?,
                listen: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Removes plays that were sent (or refused for good).
    pub fn drop_scrobbles(&self, ids: &[i64]) -> Result<()> {
        let mut db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let tx = db.conn.transaction()?;
        {
            let mut delete = tx.prepare("DELETE FROM scrobbles WHERE id = ?1")?;
            for id in ids {
                delete.execute(params![id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Empties the queue of `service` (account removed).
    pub fn clear_scrobbles(&self, service: &str) -> Result<()> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        db.conn
            .execute("DELETE FROM scrobbles WHERE service = ?1", [service])?;
        Ok(())
    }

    pub fn scrobble_count(&self, service: &str) -> Result<u32> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        Ok(db.conn.query_row(
            "SELECT COUNT(*) FROM scrobbles WHERE service = ?1",
            [service],
            |r| r.get(0),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_send_and_clear() {
        let store = Store::in_memory().unwrap();
        for i in 0..3 {
            store
                .queue_scrobble("listenbrainz", &format!("{{\"n\":{i}}}"))
                .unwrap();
        }
        assert_eq!(store.scrobble_count("listenbrainz").unwrap(), 3);
        let first = store.pending_scrobbles("listenbrainz", 2).unwrap();
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].listen, "{\"n\":0}");
        store
            .drop_scrobbles(&first.iter().map(|s| s.id).collect::<Vec<_>>())
            .unwrap();
        let rest = store.pending_scrobbles("listenbrainz", 10).unwrap();
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].listen, "{\"n\":2}");
        store.clear_scrobbles("listenbrainz").unwrap();
        assert_eq!(store.scrobble_count("listenbrainz").unwrap(), 0);
    }

    #[test]
    fn services_are_isolated() {
        let store = Store::in_memory().unwrap();
        store.queue_scrobble("listenbrainz", "lb-1").unwrap();
        store.queue_scrobble("lastfm", "lfm-1").unwrap();
        store.queue_scrobble("lastfm", "lfm-2").unwrap();

        assert_eq!(store.scrobble_count("listenbrainz").unwrap(), 1);
        assert_eq!(store.scrobble_count("lastfm").unwrap(), 2);
        assert_eq!(
            store.pending_scrobbles("listenbrainz", 10).unwrap()[0].listen,
            "lb-1"
        );
        assert_eq!(
            store
                .pending_scrobbles("lastfm", 10)
                .unwrap()
                .into_iter()
                .map(|s| s.listen)
                .collect::<Vec<_>>(),
            vec!["lfm-1", "lfm-2"]
        );

        store.clear_scrobbles("lastfm").unwrap();
        assert_eq!(store.scrobble_count("lastfm").unwrap(), 0);
        assert_eq!(store.scrobble_count("listenbrainz").unwrap(), 1);
    }

    #[test]
    fn oldest_are_dropped_per_service_past_the_cap() {
        let store = Store::in_memory().unwrap();
        store.queue_scrobble("listenbrainz", "keep-me").unwrap();
        for i in 0..MAX_SCROBBLES + 5 {
            store.queue_scrobble("lastfm", &i.to_string()).unwrap();
        }
        assert_eq!(
            store.scrobble_count("lastfm").unwrap(),
            MAX_SCROBBLES as u32
        );
        assert_eq!(store.pending_scrobbles("lastfm", 1).unwrap()[0].listen, "5");
        assert_eq!(store.scrobble_count("listenbrainz").unwrap(), 1);
        assert_eq!(
            store.pending_scrobbles("listenbrainz", 1).unwrap()[0].listen,
            "keep-me"
        );
    }

    #[test]
    fn migrates_legacy_table_to_listenbrainz() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE scrobbles (
                 id     INTEGER PRIMARY KEY AUTOINCREMENT,
                 listen TEXT NOT NULL
             );
             INSERT INTO scrobbles (listen) VALUES ('legacy-listen');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let store = Store::init(conn).unwrap();
        assert_eq!(store.scrobble_count("listenbrainz").unwrap(), 1);
        assert_eq!(store.scrobble_count("lastfm").unwrap(), 0);
        assert_eq!(
            store.pending_scrobbles("listenbrainz", 10).unwrap()[0].listen,
            "legacy-listen"
        );
    }
}
