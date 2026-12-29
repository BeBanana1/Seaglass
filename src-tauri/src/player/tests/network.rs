//! Lost connection (`network.rs`): the same track again, at the same place.

use super::*;

/// Silenced at `position`, the track to be loaded there again.
fn interrupted(paused: bool, position: f64) -> Op {
    Op::Interrupt { paused, position }
}

/// The pending try comes due, without waiting for its delay.
async fn retry(rig: &mut Rig) {
    let request = rig.player.load_req;
    rig.cmd(Cmd::RetryConnection(request)).await;
}

#[tokio::test]
async fn a_stream_cut_short_starts_again_where_it_stopped() {
    let mut rig = Rig::preloaded(&[1, 2]).await;
    rig.at(80.0).await;
    rig.event(Event::Ended(End::Eof)).await;
    // Neither the preloaded track nor the end of this one.
    assert_eq!(rig.ops(), [interrupted(false, 80.0)]);
    assert_eq!(rig.toasts(), ["info"]);
    assert_eq!(rig.shown(), Some(1));
    assert!(rig.player.state.loading);

    retry(&mut rig).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 80.0)]);
}

/// mpv may say the position is unavailable before it says the file ended (#435).
#[tokio::test]
async fn a_natural_end_whose_position_goes_first_is_not_a_cut() {
    let mut rig = Rig::preloaded(&[1, 2]).await;
    rig.at(LENGTH - 0.2).await;
    rig.event(Event::Position(None)).await;
    rig.event(Event::Ended(End::Eof)).await;
    assert_eq!(rig.toasts(), [""; 0], "no connection was lost");
    assert_eq!(rig.ops(), [], "the engine moves to the preloaded track");

    rig.event(Event::Advanced).await;
    assert_eq!(rig.ops(), [Op::DropPrevious]);
    assert_eq!(rig.shown(), Some(2));
    assert_eq!(rig.player.state.time_pos, 0.0);
}

#[tokio::test]
async fn a_cut_whose_position_goes_first_starts_again_where_it_stopped() {
    let mut rig = Rig::preloaded(&[1, 2]).await;
    rig.at(80.0).await;
    rig.event(Event::Position(None)).await;
    rig.event(Event::Ended(End::Eof)).await;
    assert_eq!(rig.toasts(), ["info"]);

    retry(&mut rig).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [interrupted(false, 80.0), play(1, 80.0)]);
}

#[tokio::test]
async fn a_stream_that_ends_early_twice_at_the_same_place_is_refused() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(80.0).await;
    rig.event(Event::Ended(End::Eof)).await;
    retry(&mut rig).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(80.2).await;
    rig.toasts();
    rig.event(Event::Ended(End::Eof)).await;
    assert_eq!(rig.toasts(), ["error:unplayable"]);
    assert_eq!(rig.shown(), Some(2));
}

#[tokio::test]
async fn a_track_the_network_refuses_is_tried_again_rather_than_skipped() {
    let mut rig = Rig::new();
    rig.pick(&[1, 2], 0).await;
    rig.resolve_with(Err(unresolved(true))).await;
    assert_eq!(rig.toasts(), ["info"]);
    rig.ops();
    for _ in 0..4 {
        retry(&mut rig).await;
        rig.resolve_with(Err(unresolved(true))).await;
        assert_eq!(rig.toasts(), [""; 0], "said once");
        assert!(rig.player.state.loading);
        assert_eq!(rig.ops(), [interrupted(false, 0.0)]);
    }
    retry(&mut rig).await;
    rig.resolve_with(Err(unresolved(true))).await;
    assert_eq!(rig.ops(), [interrupted(true, 0.0)], "nothing tries anymore");
    assert_eq!(rig.toasts(), ["error"]);
    assert!(rig.player.state.paused && !rig.player.state.loading);
    assert_eq!(rig.shown(), Some(1));
}

/// Its queue goes away with the former account: the engine keeps nothing to show (#408, #418).
#[tokio::test]
async fn another_account_stops_the_engine_while_a_try_waits() {
    let mut rig = Rig::playing(&[1]).await;
    rig.at(80.0).await;
    rig.event(Event::Ended(End::Network(None))).await;
    let request = rig.player.load_req;
    rig.ops();
    let (reply, _done) = tokio::sync::oneshot::channel();
    rig.cmd(Cmd::ForgetAccount(reply)).await;
    let ops = rig.ops();
    assert!(ops.contains(&Op::Stop));
    assert!(!ops.iter().any(|op| matches!(op, Op::Interrupt { .. })));
    rig.cmd(Cmd::RetryConnection(request)).await;
    assert!(rig.player.state.paused && !rig.player.state.loading);
}

#[tokio::test]
async fn pause_drops_the_pending_try_and_play_starts_it_at_once() {
    let mut rig = Rig::playing(&[1]).await;
    rig.at(80.0).await;
    rig.event(Event::Ended(End::Network(None))).await;
    let request = rig.player.load_req;
    rig.ops();
    rig.cmd(Cmd::TogglePause).await;
    assert!(rig.player.state.paused);
    assert_eq!(
        rig.ops(),
        [interrupted(true, 80.0)],
        "the engine knows (#418)"
    );
    rig.cmd(Cmd::RetryConnection(request)).await;
    assert!(!rig.player.state.loading);

    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    rig.opened().await;
    rig.event(Event::Ended(End::Network(None))).await;
    rig.ops();
    rig.cmd(Cmd::SetPaused(false)).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 80.0)]);
}
