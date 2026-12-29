//! Another account signs in (#408): what plays and the queue were the former one's.

use std::sync::Arc;

use super::actor::{Cmd, Opening, Player};
use crate::engine::Op;
use crate::store::Store;

impl Player {
    /// Stops, empties the queue with its history, and saves it at once: `done` runs after the
    /// write. The volume, repeat and shuffle belong to the device and stay.
    pub(super) async fn forget_account(&mut self, done: impl FnOnce() + Send + 'static) {
        self.end_blind_test().await;
        self.log_forget();
        // The same track played next is another listen, to announce and count again.
        self.listen = Default::default();
        // Answers and tries on their way are for the former queue. Paused, nothing loading anymore.
        self.drop_connection_retry();
        self.preload_req += 1;
        self.offer_req += 1;
        let tasks = [
            self.resolve_task.take(),
            self.preload_task.take(),
            self.offer_task.take(),
        ];
        for task in tasks.into_iter().flatten() {
            task.abort();
        }
        self.pending_start = None;
        self.preloading = false;
        self.next.forget();
        self.cancel_radio();
        self.cancel_suggestions();
        if self.engine.is_ok() {
            self.engine_op(Op::Stop).await;
        }
        self.loaded = false;
        self.opening = Opening::Idle;
        self.retried = None;
        self.failures = 0;
        self.hires_answers.clear();

        self.queue = self.queue.emptied();
        self.mark_queue_dirty();
        let state = &mut self.state;
        state.track = None;
        state.stream = None;
        state.hires_offer = None;
        state.normalization = None;
        state.time_pos = 0.0;
        state.duration = 0.0;
        state.cached = 0.0;
        state.buffering = false;
        state.ended = false;
        self.persist_position = true;
        // Last: they look at the queue and at the track.
        self.set_sleep_timer(None).await;
        self.apply_loop_file().await;
        self.state_changed = true;
        tracing::info!("queue emptied for another account");
        self.save_now(done);
    }
}

/// Whether the restored queue is `user`'s. Not when the app was closed in the middle of another
/// account's sign-in: it is about to be emptied.
pub(super) async fn queue_is_for(store: Option<Arc<Store>>, user: u64) -> bool {
    let Some(store) = store else { return true };
    let ours = tokio::task::spawn_blocking(move || store.is_for(user)).await;
    // Unreadable: as before the account was noted.
    ours.is_ok_and(|ours| ours.unwrap_or(true))
}

/// Asks the player to forget the former account, and waits until it is saved.
pub async fn forget_account(player: &tokio::sync::mpsc::Sender<Cmd>) -> Result<(), &'static str> {
    let (reply, done) = tokio::sync::oneshot::channel();
    let sent = player.send(Cmd::ForgetAccount(reply)).await;
    sent.map_err(|_| "player stopped")?;
    done.await.map_err(|_| "player stopped")
}
