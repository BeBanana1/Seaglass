//! Automatic radio at the end of the queue (`radio.rs`).

use super::*;

async fn on(ids: &[u64]) -> Rig {
    Rig::with(|s| s.auto_radio = true).play(ids).await
}

/// The radio asked for arrives.
async fn arrives(rig: &mut Rig, result: Result<&[u64], ()>) {
    let cmd = rig
        .sent(|cmd| matches!(cmd, Cmd::RadioResolved { .. }))
        .await;
    let Cmd::RadioResolved { request, seed, .. } = cmd else {
        unreachable!()
    };
    rig.cmd(Cmd::RadioResolved {
        request,
        seed,
        result: match result {
            Ok(ids) => Ok(ids.iter().copied().map(TrackId).collect()),
            Err(()) => Err("refused".into()),
        },
    })
    .await;
}

#[tokio::test]
async fn it_follows_the_last_track_gaplessly() {
    let mut rig = on(&[1]).await;
    rig.at(NEAR_END).await;
    arrives(&mut rig, Ok(&[1, 20, 21])).await;
    // The track it comes from is not played again.
    assert_eq!(rig.resolve_next().await, 20);
    assert_eq!(rig.ops(), [preload(20)]);
    rig.event(Event::Advanced).await;
    assert_eq!(rig.shown(), Some(20));
    let queue = rig.emitted.take("queue-state").pop().unwrap();
    assert_eq!(queue["source"]["kind"], "radio");
}

#[tokio::test]
async fn it_is_asked_for_once_per_queue() {
    let mut rig = on(&[1]).await;
    rig.at(NEAR_END).await;
    arrives(&mut rig, Err(())).await;
    rig.at(NEAR_END + 1.0).await;
    assert_eq!(rig.player.radio.asked, Some(TrackId(1)));
    rig.cmd(Cmd::AddToQueue(TrackId(2))).await;
    assert_eq!(rig.player.radio.asked, None);
    assert_eq!(rig.toasts(), [""; 0]);
}

#[tokio::test]
async fn playback_waits_for_a_radio_on_its_way() {
    let mut rig = on(&[1]).await;
    rig.at(NEAR_END).await;
    rig.ended().await;
    assert!(!rig.player.state.ended);
    arrives(&mut rig, Ok(&[20])).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(20, 0.0)]);
}

#[tokio::test]
async fn the_queue_ends_when_the_radio_fails_or_brings_nothing_new() {
    for answer in [Err(()), Ok(&[1][..])] {
        let mut rig = on(&[1]).await;
        rig.at(NEAR_END).await;
        rig.ended().await;
        arrives(&mut rig, answer).await;
        assert!(rig.player.state.ended);
        assert!(!rig.player.state.loading);
    }
}

#[tokio::test]
async fn it_does_not_interrupt_what_was_started_meanwhile() {
    let mut rig = on(&[1]).await;
    rig.at(NEAR_END).await;
    rig.ended().await;
    rig.pick(&[5, 6], 0).await;
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(rig.shown(), Some(5));
    assert!(!rig.player.state.ended);
    assert_eq!(rig.player.queue.peek_next(), Some(TrackId(6)));
}

/// The last track, played again while its radio is on its way, is heard to the end (#289).
#[tokio::test]
async fn it_waits_for_the_track_played_again_meanwhile() {
    let mut rig = on(&[1]).await;
    rig.at(NEAR_END).await;
    rig.ended().await;
    rig.cmd(Cmd::TogglePause).await;
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(rig.shown(), Some(1));
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 0.0)]);
    assert_eq!(rig.player.queue.peek_next(), Some(TrackId(20)));
}

/// Pause while the radio is on its way (#455): it extends the queue, nothing starts by itself.
#[tokio::test]
async fn pause_while_it_is_awaited_holds() {
    let mut rig = on(&[1]).await;
    rig.at(NEAR_END).await;
    rig.ended().await;
    rig.cmd(Cmd::SetPaused(true)).await;
    let told = Op::Interrupt {
        paused: true,
        position: LENGTH,
    };
    assert_eq!(rig.ops(), [told]);
    assert!(rig.player.state.waits_for_play());

    arrives(&mut rig, Ok(&[20])).await;
    assert!(!rig.player.state.loading && !rig.player.preloading);
    assert_eq!(rig.ops(), [], "nothing is loaded for it to follow");

    rig.cmd(Cmd::SetPaused(false)).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 0.0)]);
    assert_eq!(rig.player.queue.peek_next(), Some(TrackId(20)));
}

/// The button says Pause until the engine is idle, Play after that (#289 above).
#[tokio::test]
async fn the_button_pauses_while_it_says_so() {
    let mut rig = on(&[1]).await;
    rig.event(Event::Idle(false)).await;
    rig.at(NEAR_END).await;
    rig.ended().await;
    rig.cmd(Cmd::TogglePause).await;
    assert!(rig.player.state.paused && !rig.player.state.loading);
}

#[tokio::test]
async fn turned_off_the_queue_just_ends() {
    let mut rig = Rig::playing(&[1]).await;
    rig.at(NEAR_END).await;
    rig.ended().await;
    assert!(rig.player.state.ended);
    assert!(rig.player.radio_task.is_none());
}

/// Play from the remote or from a Jam guest, who are told that nothing plays (#404).
#[tokio::test]
async fn play_after_the_end_starts_the_last_track_over() {
    let mut rig = Rig::playing(&[1]).await;
    rig.ended().await;
    assert!(rig.player.state.waits_for_play());
    rig.ops();
    rig.cmd(Cmd::SetPaused(false)).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 0.0)]);
    assert!(!rig.player.state.waits_for_play());
}
