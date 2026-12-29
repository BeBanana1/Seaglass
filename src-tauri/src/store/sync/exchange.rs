//! The steps of an exchange between two devices (gitea#430), each in one transaction that first reads
//! whose data is kept (#456). Another account that signs in meanwhile (`Store::hand_over`) comes
//! before or after a step, never in the middle: what the former one listened to, or how far its sync
//! had got, would otherwise be written into the history just cleared for the next one.

use rusqlite::{Transaction, params};

use super::{KEY_STATE, Outbox, Outgoing, PlayBatch, SyncState, merge, outgoing};
use crate::store::{Result, Store, StoreError, account};

impl Store {
    /// The phone's next batch; `None` if the history is no longer `account`'s.
    pub fn plays_to_send(
        &self,
        account: Option<u64>,
        after: i64,
        limit: usize,
    ) -> Result<Option<Outbox>> {
        let own = self.device_id()?;
        self.while_owned(
            |owner| owner == account,
            |tx| outgoing(tx, &own, after, Outgoing::Own, limit),
        )
    }

    /// On the phone: adds the computer's batch and keeps how far the sync has got. Returns how many
    /// plays were added, `None` if the history is no longer `account`'s.
    pub fn receive_plays(
        &self,
        account: Option<u64>,
        batch: &PlayBatch,
        state: &SyncState,
    ) -> Result<Option<usize>> {
        let own = self.device_id()?;
        let state = serde_json::to_string(state)?;
        self.while_owned(
            |owner| owner == account,
            |tx| {
                let added = merge(tx, batch, &own)?;
                tx.execute(
                    "INSERT INTO kv (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![KEY_STATE, state],
                )?;
                // Whoever asks next reads the database, once this transaction is over.
                let mut settings = self.settings.lock().map_err(|_| StoreError::Poisoned)?;
                settings.remove(KEY_STATE);
                Ok(added)
            },
        )
    }

    /// On the computer: adds the batch of the phone `device`, and reads its next one, after `since`.
    /// `None` if the history is not that of `account`, the phone's; nothing tells when one of the
    /// two is unknown (0.7.0 and before, never signed in).
    pub fn answer_plays(
        &self,
        account: Option<u64>,
        batch: &PlayBatch,
        device: &str,
        since: i64,
        limit: usize,
    ) -> Result<Option<(usize, Outbox)>> {
        let own = self.device_id()?;
        self.while_owned(
            |owner| owner.zip(account).is_none_or(|(own, theirs)| own == theirs),
            |tx| {
                let added = merge(tx, batch, &own)?;
                let outbox = outgoing(tx, &own, since, Outgoing::Except(device), limit)?;
                Ok((added, outbox))
            },
        )
    }

    /// `step`, all or nothing, if `accepts` the user whose data is kept.
    fn while_owned<T>(
        &self,
        accepts: impl FnOnce(Option<u64>) -> bool,
        step: impl FnOnce(&Transaction) -> Result<T>,
    ) -> Result<Option<T>> {
        let mut db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let tx = db.conn.transaction()?;
        if !accepts(account::owner_in(&tx)?) {
            return Ok(None);
        }
        let done = step(&tx)?;
        tx.commit()?;
        Ok(Some(done))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::plays::tests::play;

    const PHONE: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

    fn store_of(user: u64) -> Store {
        let store = Store::in_memory().unwrap();
        store.set_owner(user).unwrap();
        store
    }

    fn count(store: &Store) -> usize {
        store.played_track_ids().unwrap().len()
    }

    /// The answer to a call made under the former account arrives once the next one is there.
    #[test]
    fn a_late_answer_writes_nothing_for_the_next_account() {
        let pc = store_of(1);
        play(&pc, 1, 10, 1_000);
        let batch = pc.outgoing_plays(0, Outgoing::Except(PHONE), 10).unwrap();
        let state = SyncState {
            pulled: batch.cursor,
            ..SyncState::default()
        };

        let phone = store_of(1);
        play(&phone, 2, 20, 2_000);
        assert!(phone.plays_to_send(Some(1), 0, 10).unwrap().is_some());
        phone.hand_over(2, &[], ("ui", &())).unwrap();
        assert!(phone.plays_to_send(Some(1), 0, 10).unwrap().is_none());
        let late = phone.receive_plays(Some(1), &batch.batch, &state).unwrap();
        assert_eq!((late, count(&phone)), (None, 0));
        assert_eq!(phone.sync_state().unwrap(), SyncState::default());

        // The next account's own sync goes on, and what it keeps is read back.
        let added = phone.receive_plays(Some(2), &batch.batch, &state).unwrap();
        assert_eq!((added, count(&phone)), (Some(1), 1));
        assert_eq!(phone.sync_state().unwrap(), state);
    }

    #[test]
    fn the_computer_answers_its_own_account_only() {
        let phone = store_of(1);
        play(&phone, 2, 20, 2_000);
        let device = phone.device_id().unwrap();
        let sent = phone.outgoing_plays(0, Outgoing::Own, 10).unwrap().batch;
        let pc = store_of(2);
        play(&pc, 1, 10, 1_000);
        let answer = |account| pc.answer_plays(account, &sent, &device, 0, 10).unwrap();
        assert!(answer(Some(1)).is_none());
        assert_eq!(count(&pc), 1);
        // An older phone does not say.
        let (added, outbox) = answer(None).unwrap();
        assert_eq!((added, outbox.batch.plays.len()), (1, 1));
        let (added, outbox) = answer(Some(2)).unwrap();
        assert_eq!((added, outbox.batch.plays.len()), (0, 1));
    }

    /// Accounts that change while exchanges go on: nothing of one is ever left to the other.
    #[test]
    fn a_change_of_account_never_lands_inside_a_step() {
        let pc = store_of(1);
        play(&pc, 1, 10, 1_000);
        let batch = pc.outgoing_plays(0, Outgoing::Except(PHONE), 10).unwrap();
        let state = SyncState {
            pulled: 7,
            ..SyncState::default()
        };
        for _ in 0..50 {
            let phone = store_of(1);
            std::thread::scope(|s| {
                s.spawn(|| phone.receive_plays(Some(1), &batch.batch, &state).unwrap());
                s.spawn(|| phone.hand_over(2, &[], ("ui", &())).unwrap());
                s.spawn(|| phone.sync_state().unwrap());
            });
            assert_eq!(count(&phone), 0);
            assert_eq!(phone.sync_state().unwrap(), SyncState::default());
        }
    }
}
