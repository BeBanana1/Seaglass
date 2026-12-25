//! What is kept: queue, position and listens (`persist.rs`).

use std::time::Instant;

use super::*;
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
