//! The whole listening history, out to the library export and back in from its file (#346). Back
//! in, it is merged like the plays of another device: a play already here is not added again.

use std::collections::{BTreeSet, HashMap};

use super::{BATCH, PLAY_COLUMNS, PlayBatch, SyncPlay, read_play, records};
use crate::store::{Result, Store, StoreError, formats};

impl Store {
    /// Every play, whatever device it was played on, oldest first, with its records.
    pub fn every_play(&self) -> Result<PlayBatch> {
        let own = self.device_id()?;
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let plays: Vec<SyncPlay> = db
            .conn
            .prepare(&format!(
                "SELECT {PLAY_COLUMNS}, {} FROM plays p ORDER BY p.played_at, p.id",
                formats::COLUMNS
            ))?
            .query_map([], |r| Ok(read_play(r, &own)?.1))?
            .collect::<rusqlite::Result<_>>()?;
        records(&db.conn, plays)
    }

    /// Adds the plays of an export missing here, those played on this device included; returns
    /// how many. By batches: the player can write between two of them, and an import cut short
    /// can simply be done again.
    pub fn restore_plays(&self, history: PlayBatch) -> Result<usize> {
        let own = self.device_id()?;
        let tracks: HashMap<u64, _> = history.tracks.iter().map(|t| (t.id.0, t)).collect();
        let albums: HashMap<u64, _> = history.albums.iter().map(|a| (a.id, a)).collect();
        let mut added = 0;
        for plays in history.plays.chunks(BATCH) {
            // Only the records of these plays: pruning removes those that no play uses yet.
            let track_ids: BTreeSet<u64> = plays.iter().map(|p| p.track_id).collect();
            let album_ids: BTreeSet<u64> = plays.iter().filter_map(|p| p.album_id).collect();
            added += self.insert_plays(
                plays.iter(),
                track_ids.iter().filter_map(|id| tracks.get(id).copied()),
                album_ids.iter().filter_map(|id| albums.get(id).copied()),
                &own,
            )?;
        }
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::plays::tests::play;
    use super::*;
    use crate::store::Outgoing;

    #[test]
    fn a_restored_play_keeps_its_device() {
        let pc = Store::in_memory().unwrap();
        let phone = Store::in_memory().unwrap();
        play(&pc, 1, 10, 100);
        play(&phone, 2, 20, 200);
        let pc_id = pc.device_id().unwrap();
        let phone_id = phone.device_id().unwrap();
        let pushed = phone.outgoing_plays(0, Outgoing::Own, BATCH).unwrap().batch;
        pc.merge_plays(&pushed, &pc_id).unwrap();

        let saved = pc.every_play().unwrap();
        let devices: Vec<&str> = saved.plays.iter().map(|p| p.device.as_str()).collect();
        assert_eq!(devices, [pc_id.as_str(), phone_id.as_str()]);

        pc.clear_plays().unwrap();
        assert_eq!(pc.restore_plays(saved).unwrap(), 2);
        // Its own play is its own again, and the phone does not get its own back.
        let own = pc.outgoing_plays(0, Outgoing::Own, BATCH).unwrap().batch;
        assert_eq!(own.plays.len(), 1);
        assert_eq!(own.plays[0].track_id, 1);
        let to_phone = pc
            .outgoing_plays(0, Outgoing::Except(&phone_id), BATCH)
            .unwrap()
            .batch;
        assert_eq!(to_phone.plays.len(), 1);
        assert_eq!(to_phone.plays[0].track_id, 1);
    }

    #[test]
    fn more_plays_than_a_batch_all_come_back_with_their_records() {
        let store = Store::in_memory().unwrap();
        let count = BATCH as u64 + 5;
        for i in 0..count {
            play(&store, i + 1, i % 7 + 1, i as i64);
        }
        let saved = store.every_play().unwrap();
        assert_eq!(saved.tracks.len(), count as usize);

        let other = Store::in_memory().unwrap();
        assert_eq!(other.restore_plays(saved).unwrap(), count as usize);
        let back = other.every_play().unwrap();
        assert_eq!(back.tracks.len(), count as usize);
        assert_eq!(back.albums.len(), 7);
    }
}
