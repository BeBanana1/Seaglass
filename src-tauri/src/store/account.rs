//! Account the kept data belongs to (#408). What is tied to an account is cleared when another one
//! signs in, and only then: signing out and in again with the same account loses nothing.

use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::{Result, Store, StoreError, plays, sync};

const KEY_OWNER: &str = "account.user";

/// `Store::owner`, for a transaction that must not end under another account.
pub(super) fn owner_in(conn: &Connection) -> Result<Option<u64>> {
    let json: Option<String> = conn
        .query_row("SELECT value FROM kv WHERE key = ?1", [KEY_OWNER], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(json.map(|j| serde_json::from_str(&j)).transpose()?)
}

impl Store {
    /// User whose data is kept here; `None` before the first session of a version that notes it.
    pub fn owner(&self) -> Result<Option<u64>> {
        self.get_setting(KEY_OWNER)
    }

    /// Whether the kept data is `user`'s, or nobody's yet.
    pub fn is_for(&self, user: u64) -> Result<bool> {
        Ok(self.owner()?.is_none_or(|owner| owner == user))
    }

    pub fn set_owner(&self, user: u64) -> Result<()> {
        self.set_setting(KEY_OWNER, &user)
    }

    /// `user` takes over from another account: the listening history and how far its sync has got
    /// (#456), the listens waiting for a scrobbling service, the custom smart playlists, the copies
    /// of the lists (#533) and the settings `forgotten` go, `(key, value)` is saved. All or nothing: an interrupted clearing
    /// starts again at the next launch, since the owner is still the former one.
    pub fn hand_over(
        &self,
        user: u64,
        forgotten: &[&str],
        (key, value): (&str, &impl Serialize),
    ) -> Result<()> {
        let saved = [
            (key, serde_json::to_string(value)?),
            (KEY_OWNER, serde_json::to_string(&user)?),
        ];
        let forgotten = || forgotten.iter().chain([&sync::KEY_STATE]);
        let mut db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        // Under the lock, as in `clear_snapshots`: no list of the former account is written after.
        self.snapshot_generation.fetch_add(1, Ordering::SeqCst);
        let tx = db.conn.transaction()?;
        tx.execute_batch(plays::CLEAR)?;
        tx.execute_batch("DELETE FROM smart_lists; DELETE FROM scrobbles; DELETE FROM snapshots;")?;
        for key in forgotten() {
            tx.execute("DELETE FROM kv WHERE key = ?1", [key])?;
        }
        for (key, json) in &saved {
            tx.execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, json],
            )?;
        }
        tx.commit()?;
        let mut settings = self.settings.lock().map_err(|_| StoreError::Poisoned)?;
        for key in forgotten() {
            settings.insert((*key).to_owned(), None);
        }
        for (key, json) in saved {
            settings.insert(key.to_owned(), Some(json));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SyncState;
    use crate::store::plays::tests::play;

    #[test]
    fn another_account_starts_without_the_listens_and_smart_playlists() {
        let store = Store::in_memory().unwrap();
        assert!(store.owner().unwrap().is_none() && store.is_for(1).unwrap());
        store.set_owner(1).unwrap();
        assert!(store.is_for(1).unwrap() && !store.is_for(2).unwrap());
        store.queue_scrobble("lastfm", "{}").unwrap();
        store.set_setting("mine", &"a").unwrap();
        store.set_setting("device", &"b").unwrap();
        let synced = SyncState {
            pulled: 40,
            ..SyncState::default()
        };
        store.set_sync_state(&synced).unwrap();
        play(&store, 1, 10, 1_000);
        assert_eq!(store.played_track_ids().unwrap().len(), 1);
        store
            .db
            .lock()
            .unwrap()
            .conn
            .execute(
                "INSERT INTO smart_lists (id, name, json, created_at, updated_at)
                 VALUES ('x', 'x', '{}', 0, 0)",
                [],
            )
            .unwrap();

        let asked = store.snapshot_generation();
        store
            .put_snapshot("home", &"former", 1, None, asked)
            .unwrap();

        store.hand_over(2, &["mine"], ("ui", &"new")).unwrap();
        // Neither the copies kept nor a list still on its way (#533).
        assert_eq!(store.get_snapshot::<String>("home").unwrap(), None);
        store
            .put_snapshot("home", &"former", 1, None, asked)
            .unwrap();
        assert_eq!(store.get_snapshot::<String>("home").unwrap(), None);
        assert_eq!(store.owner().unwrap(), Some(2));
        assert_eq!(store.get_setting::<String>("mine").unwrap(), None);
        assert_eq!(store.get_setting::<String>("ui").unwrap().unwrap(), "new");
        assert_eq!(store.get_setting::<String>("device").unwrap().unwrap(), "b");
        assert!(store.played_track_ids().unwrap().is_empty());
        // A track of the former history, asked for before.
        let late = crate::jam::testing::track(1);
        store.save_played_tracks(&[late]).unwrap();
        let tracks = "SELECT COUNT(*) FROM played_tracks";
        let kept = store
            .db
            .lock()
            .unwrap()
            .conn
            .query_row(tracks, [], |r| r.get(0));
        assert_eq!(kept, Ok(0));
        // The computer sends the listens of the new account from the first one.
        assert_eq!(store.sync_state().unwrap(), SyncState::default());
        assert!(store.custom_smart_lists().unwrap().is_empty());
        assert_eq!(store.scrobble_count("lastfm").unwrap(), 0);
    }
}
