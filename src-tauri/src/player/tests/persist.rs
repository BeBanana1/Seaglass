//! What is kept: queue, position and listens (`persist.rs`).

use std::time::Instant;

use super::*;
use crate::player::account::queue_is_for;
use crate::player::queue::Repeat;
use crate::player::sleep::SleepRequest;
use crate::store::Store;

/// Playing `ids`, with a store in memory.
async fn stored(ids: &[u64]) -> (Rig, Arc<Store>) {
    let store = Arc::new(Store::in_memory().unwrap());
    let mut rig = Rig::new();
    rig.player.store = Some(Arc::clone(&store));
    (rig.play(ids).await, store)
}

/// Writes what is due, as if the last write were old enough.
async fn save(rig: &mut Rig) {
    rig.player.last_persist = Instant::now() - Duration::from_secs(20);
    rig.player.persist_if_due();
    if let Some(write) = rig.player.last_write.take() {
        write.await.unwrap();
    }
}

#[tokio::test]
async fn the_queue_comes_back_paused_where_it_was() {
    let (mut rig, store) = stored(&[1, 2, 3]).await;
    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(42.0).await;
    save(&mut rig).await;

    let mut rig = Rig::new();
    rig.player
        .apply_restored(store.load_volume(), store.load_player());
    let state = &rig.player.state;
    assert!(state.paused && !state.loading);
    assert_eq!((state.time_pos, state.duration), (42.0, LENGTH));
    assert_eq!(rig.shown(), Some(2));
    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(2, 42.0)]);
}

/// Paused with everything saved, the actor sleeps (#276).
#[tokio::test]
async fn nothing_wakes_the_actor_once_all_is_saved() {
    let (mut rig, _store) = stored(&[1, 2]).await;
    assert!(rig.player.tick_due());
    rig.event(Event::Paused(true)).await;
    save(&mut rig).await;
    assert!(!rig.player.tick_due());
    rig.cmd(Cmd::Seek(10.0)).await;
    assert!(rig.player.tick_due());
}

#[tokio::test]
async fn a_track_is_announced_once_then_counted_at_half_its_length() {
    let (mut rig, store) = stored(&[1, 2]).await;
    for second in 2..=100 {
        rig.at(f64::from(second)).await;
    }
    // Announced by the first position, before `stored` forgot it.
    assert_eq!(rig.emitted.take("scrobble-now").len(), 0);
    assert_eq!(store.played_track_ids().unwrap().len(), 0);
    rig.at(101.0).await;
    let counted = async {
        while rig.emitted.take("scrobble-listened").is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), counted)
        .await
        .expect("the listen was not counted");
    assert!(store.played_track_ids().unwrap().contains(&TrackId(1)));

    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(0.5).await;
    rig.at(1.0).await;
    let announced = rig.emitted.take("scrobble-now");
    assert_eq!(announced.len(), 1);
    assert_eq!(announced[0]["id"], 2);
}

/// Another account signs in while the former one's queue plays (#408).
#[tokio::test]
async fn another_account_starts_with_an_empty_queue() {
    let (mut rig, store) = stored(&[1, 2, 3]).await;
    rig.cmd(Cmd::SetShuffle(true)).await;
    rig.cmd(Cmd::SetSuggestions(true)).await;
    rig.cmd(Cmd::SetRepeat(Repeat::All)).await;
    rig.cmd(Cmd::SetVolume(40)).await;
    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.cmd(Cmd::SetSleepTimer(Some(SleepRequest::EndOfTrack)))
        .await;
    save(&mut rig).await;
    rig.forget();

    let (reply, done) = tokio::sync::oneshot::channel();
    rig.cmd(Cmd::ForgetAccount(reply)).await;
    done.await.unwrap();
    assert!(rig.ops().contains(&Op::Stop));
    let state = &rig.player.state;
    assert!(state.paused && !state.loading);
    assert!(!state.has_next && !state.has_previous);
    assert_eq!((state.time_pos, state.duration), (0.0, 0.0));
    assert_eq!(state.sleep, None);
    assert_eq!((state.shuffle, state.repeat), (true, Repeat::All));
    assert!(rig.player.queue.suggests());
    assert_eq!(rig.shown(), None);
    // Nothing left to play, nor to go back to.
    for cmd in [Cmd::TogglePause, Cmd::Next, Cmd::Previous] {
        rig.cmd(cmd).await;
    }
    let (reply, undone) = tokio::sync::oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(reply)).await;
    assert!(!undone.await.unwrap());
    assert!(!rig.player.state.loading);

    // Saved before the answer: a crash right after does not bring the queue back.
    let saved = store.load_player().unwrap().unwrap();
    assert_eq!(saved.queue, rig.player.queue);
    assert_eq!((saved.position, saved.tracks.len()), (0.0, 0));
    assert_eq!(store.load_volume().unwrap(), Some(rig.player.state.volume));
}

/// The next save waits for it (#455): the app goes on after this one.
#[tokio::test]
async fn a_save_asked_for_is_waited_for_like_any_other() {
    let (mut rig, _store) = stored(&[1]).await;
    let (reply, done) = std::sync::mpsc::channel();
    rig.cmd(Cmd::Flush(reply)).await;
    let write = rig.player.last_write.take();
    write.expect("the write was let go").await.unwrap();
    done.try_recv().expect("it ends once everything is written");
}

/// The answer to a load of the former account comes after the change.
#[tokio::test]
async fn a_late_stream_does_not_start_for_another_account() {
    let mut rig = Rig::new();
    rig.pick(&[1, 2], 0).await;
    let (request, slot) = rig.asked_current().await;
    let (reply, done) = tokio::sync::oneshot::channel();
    rig.cmd(Cmd::ForgetAccount(reply)).await;
    done.await.unwrap();
    assert!(rig.player.state.paused && !rig.player.state.loading);
    rig.ops();
    let late = Ok(Box::new((track(1), stream(TrackId(1)))));
    rig.cmd(Cmd::Resolved {
        request,
        slot,
        result: late,
    })
    .await;
    assert!(rig.ops().is_empty());
    assert_eq!(rig.shown(), None);
}

/// The same track, started just as early by both accounts, is announced for each of them.
#[tokio::test]
async fn the_same_track_is_a_new_listen_for_another_account() {
    let (mut rig, _store) = stored(&[1]).await;
    let (reply, done) = tokio::sync::oneshot::channel();
    rig.cmd(Cmd::ForgetAccount(reply)).await;
    done.await.unwrap();
    rig.forget();
    rig.pick(&[1], 0).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(1.0).await;
    assert_eq!(rig.emitted.take("scrobble-now").len(), 1);
}

/// Closed in the middle of another account's sign-in: the queue is not resumed at launch.
#[tokio::test]
async fn the_queue_of_another_account_does_not_resume() {
    let store = Arc::new(Store::in_memory().unwrap());
    assert!(queue_is_for(None, 2).await);
    assert!(queue_is_for(Some(Arc::clone(&store)), 2).await);
    store.set_owner(1).unwrap();
    assert!(queue_is_for(Some(Arc::clone(&store)), 1).await);
    assert!(!queue_is_for(Some(store), 2).await);
}
