//! What reaches the UI, and how often (`emit.rs`).

use super::*;

#[tokio::test]
async fn the_state_goes_out_only_when_it_changed() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.event(Event::Buffering(false)).await;
    assert_eq!(rig.emitted.take("player-state").len(), 0);
    rig.event(Event::Buffering(true)).await;
    assert_eq!(rig.emitted.take("player-state").len(), 1);
}

#[tokio::test]
async fn positions_are_held_back_but_not_a_seek() {
    let mut rig = Rig::playing(&[1, 2]).await;
    for i in 0..20 {
        rig.at(10.0 + f64::from(i) / 100.0).await;
    }
    let sent = rig.emitted.take("player-state").len();
    assert!(sent <= 2, "{sent} for 20 positions at once");
    assert!(!rig.changes.has_changed().unwrap(), "only the time moved");

    rig.cmd(Cmd::Seek(90.0)).await;
    let states = rig.emitted.take("player-state");
    assert_eq!(states.last().unwrap()["timePos"], 90.0);
    assert!(rig.changes.has_changed().unwrap());
}

#[tokio::test]
async fn the_queue_goes_out_only_when_it_changed() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(20.0).await;
    rig.cmd(Cmd::Seek(30.0)).await;
    assert_eq!(rig.emitted.take("queue-state").len(), 0);
    rig.cmd(Cmd::AddToQueue(TrackId(9))).await;
    let queues = rig.emitted.take("queue-state");
    assert_eq!(queues.len(), 1);
    assert_eq!(queues[0]["manual"][0]["id"], 9);
    assert_eq!(queues[0]["upcoming"][0]["id"], 2);
}
