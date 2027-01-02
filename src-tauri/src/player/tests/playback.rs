//! Engine window: loading, gapless, errors (`playback.rs`).

use super::*;
use crate::player::Repeat;
use crate::player::sleep::SleepRequest;

#[tokio::test]
async fn a_picked_track_shows_at_once_and_plays_when_its_stream_arrives() {
    let mut rig = Rig::new();
    rig.pick(&[1, 2, 3], 1).await;
    assert_eq!(rig.shown(), Some(2));
    assert!(rig.player.state.loading);
    assert_eq!(rig.ops(), []);

    rig.resolve().await;
    assert_eq!(rig.ops(), [play(2, 0.0)]);
    assert!(!rig.player.state.loading);
    assert!(!rig.player.state.paused);
    assert!(rig.player.state.stream.is_some());
}

#[tokio::test]
async fn the_answer_for_a_track_left_meanwhile_is_ignored() {
    let mut rig = Rig::new();
    rig.pick(&[1, 2], 0).await;
    let (request, slot) = rig.asked_current().await;
    rig.cmd(Cmd::Next).await;
    let late = Ok(Box::new((track(1), stream(TrackId(1)))));
    rig.cmd(Cmd::Resolved {
        request,
        slot,
        result: late,
    })
    .await;
    assert_eq!(rig.ops(), []);
    assert!(rig.player.state.loading, "still waiting for track 2");

    rig.resolve().await;
    assert_eq!(rig.ops(), [play(2, 0.0)]);
}

#[tokio::test]
async fn the_next_track_is_preloaded_thirty_seconds_from_the_end() {
    let mut rig = Rig::playing(&[1, 2, 3]).await;
    rig.at(LENGTH - 31.0).await;
    assert!(!rig.player.preloading);
    rig.at(LENGTH - 29.0).await;
    assert_eq!(rig.resolve_next().await, 2);
    assert_eq!(rig.ops(), [preload(2)]);
    assert!(rig.player.state.next_ready);
    // Asked once.
    rig.at(LENGTH - 28.0).await;
    assert!(!rig.player.preloading);
}

#[tokio::test]
async fn the_queue_follows_the_engine_to_the_preloaded_track() {
    let mut rig = Rig::preloaded(&[1, 2, 3]).await;
    rig.event(Event::Advanced).await;
    assert_eq!(rig.ops(), [Op::DropPrevious]);
    assert_eq!(rig.shown(), Some(2));
    let state = &rig.player.state;
    assert_eq!(state.time_pos, 0.0);
    assert!(state.has_previous && state.has_next && !state.next_ready);
    // A second one would be the echo of a window already replaced.
    rig.event(Event::Advanced).await;
    assert_eq!(rig.ops(), []);
    assert_eq!(rig.shown(), Some(2));
}

#[tokio::test]
async fn nothing_is_preloaded_when_the_track_must_not_be_followed() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.cmd(Cmd::SetRepeat(Repeat::One)).await;
    assert_eq!(rig.ops(), [Op::LoopCurrent(true)]);
    rig.at(NEAR_END).await;
    assert!(!rig.player.preloading, "repeat One");

    let mut rig = Rig::playing(&[1, 2]).await;
    rig.cmd(Cmd::SetSleepTimer(Some(SleepRequest::EndOfTrack)))
        .await;
    rig.at(NEAR_END).await;
    assert!(
        !rig.player.preloading,
        "sleep timer at the end of the track"
    );
}

#[tokio::test]
async fn a_change_to_the_queue_removes_the_preloaded_track() {
    let mut rig = Rig::preloaded(&[1, 2, 3]).await;
    rig.cmd(Cmd::PlayNext(TrackId(9))).await;
    assert_eq!(rig.ops(), [Op::RemoveNext]);
    assert!(!rig.player.state.next_ready);
    rig.at(NEAR_END + 1.0).await;
    assert_eq!(rig.resolve_next().await, 9);
    assert_eq!(rig.ops(), [preload(9)]);
}

#[tokio::test]
async fn a_change_further_down_the_queue_keeps_the_preloaded_track() {
    let mut rig = Rig::playing(&[1, 2]).await;
    let ids = vec![TrackId(7), TrackId(8), TrackId(9)];
    rig.cmd(Cmd::Enqueue { ids, next: false }).await;
    rig.at(NEAR_END).await;
    assert_eq!(rig.resolve_next().await, 7);
    rig.forget();

    rig.cmd(Cmd::MoveInQueue { from: 1, to: 2 }).await;
    assert_eq!(rig.ops(), []);
    assert!(rig.player.state.next_ready);
    rig.cmd(Cmd::MoveInQueue { from: 0, to: 2 }).await;
    assert_eq!(rig.ops(), [Op::RemoveNext]);
}

/// The engine had already moved on when the queue stopped wanting that track (#289).
#[tokio::test]
async fn a_track_removed_just_as_it_starts_is_replaced() {
    let mut rig = Rig::preloaded(&[1, 2, 3]).await;
    rig.event(Event::Started(Some(99))).await;
    rig.cmd(Cmd::PlayNext(TrackId(9))).await;
    assert_eq!(rig.ops(), [Op::RemoveNext, Op::Stop]);
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(9, 0.0)]);

    // Same, removed just before the engine says it started.
    let mut rig = Rig::preloaded(&[1, 2, 3]).await;
    rig.cmd(Cmd::PlayNext(TrackId(9))).await;
    assert_eq!(rig.ops(), [Op::RemoveNext]);
    rig.event(Event::Started(Some(99))).await;
    assert_eq!(rig.ops(), [Op::Stop]);
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(9, 0.0)]);
}

/// Events of the replaced file are still in the channel right after `Op::Play` (#269).
#[tokio::test]
async fn the_replaced_file_no_longer_counts_once_another_is_asked_for() {
    let mut rig = Rig::playing(&[1, 2, 3]).await;
    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.at(150.0).await;
    rig.event(Event::Duration(Some(10.0))).await;
    rig.event(Event::Ended(End::Eof)).await;
    rig.event(Event::Started(Some(rig.engine.play_id() - 1)))
        .await;
    rig.at(150.0).await;
    assert_eq!(rig.shown(), Some(2));
    assert_eq!(rig.player.state.time_pos, 0.0);
    assert_eq!(rig.player.state.duration, LENGTH);

    rig.opened().await;
    rig.at(4.0).await;
    assert_eq!(rig.player.state.time_pos, 4.0);
}

#[tokio::test]
async fn a_pause_reported_while_the_file_opens_holds() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.event(Event::Paused(true)).await;
    assert!(!rig.player.state.paused, "may be the replaced file's");
    rig.event(Event::Started(Some(rig.engine.play_id()))).await;
    assert!(rig.player.state.paused);
}

#[tokio::test]
async fn without_a_preload_the_end_of_a_track_loads_the_next_one() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(NEAR_END).await;
    let (request, id) = rig.asked_next().await;
    rig.cmd(Cmd::Resolved {
        request,
        slot: Slot::Next(id),
        result: Err(unresolved(false)),
    })
    .await;
    assert_eq!(rig.toasts(), [""; 0], "the current track goes on");
    rig.at(NEAR_END + 1.0).await;
    assert!(!rig.player.preloading, "not at every position");

    rig.ended().await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(2, 0.0)]);
    rig.opened().await;
    rig.ended().await;
    assert!(rig.player.state.ended);
    assert_eq!(rig.shown(), Some(2));
}

#[tokio::test]
async fn an_engine_error_asks_for_a_new_address_once_then_moves_on() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(42.0).await;
    rig.event(Event::Ended(End::Error(None))).await;
    assert_eq!(rig.toasts(), [""; 0]);
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 42.0)]);

    // The new file started, then failed too.
    rig.event(Event::Started(Some(rig.engine.play_id()))).await;
    rig.event(Event::Ended(End::Error(None))).await;
    assert_eq!(rig.toasts(), ["error:unplayable"]);
    assert_eq!(rig.shown(), Some(2));
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(2, 0.0)]);
}

/// The file played until then fails while the next one is resolved, or just before it starts
/// (#455).
#[tokio::test]
async fn an_error_of_the_replaced_file_does_not_reach_the_new_track() {
    for end in [End::Error(None), End::Network(None), End::OutputFailed] {
        let mut rig = Rig::playing(&[1, 2, 3]).await;
        rig.cmd(Cmd::Next).await;
        rig.event(Event::Ended(end.clone())).await;
        assert!(rig.player.state.loading, "{end:?}");
        rig.resolve().await;
        rig.event(Event::Ended(end.clone())).await;
        assert_eq!(rig.ops(), [play(2, 0.0)], "{end:?}");
        assert_eq!(rig.toasts(), [""; 0], "{end:?}");
        assert!(rig.player.retried.is_none(), "{end:?}: its try is left");

        rig.opened().await;
        rig.at(4.0).await;
        assert_eq!(rig.shown(), Some(2));
        assert_eq!(rig.player.state.time_pos, 4.0);
    }
}

#[tokio::test]
async fn an_engine_error_while_paused_waits_for_play() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(42.0).await;
    rig.event(Event::Paused(true)).await;
    rig.event(Event::Ended(End::Error(None))).await;
    assert!(!rig.player.state.loading);
    assert_eq!(rig.toasts(), [""; 0]);
    rig.cmd(Cmd::SetPaused(false)).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 42.0)]);
}

#[tokio::test]
async fn three_unplayable_tracks_in_a_row_stop_playback() {
    let mut rig = Rig::playing(&[1, 2, 3, 4, 5]).await;
    rig.cmd(Cmd::Next).await;
    for _ in 0..2 {
        rig.resolve_with(Err(unresolved(false))).await;
        assert_eq!(rig.toasts(), ["error:unplayable"]);
    }
    rig.resolve_with(Err(unresolved(false))).await;
    assert_eq!(rig.toasts(), ["error:unplayable", "error:stopped"]);
    assert_eq!(rig.ops(), [Op::Stop]);
    assert!(rig.player.state.paused);
    assert_eq!(rig.shown(), Some(4), "Play tries this one again");
}

#[tokio::test]
async fn a_track_that_opens_clears_the_earlier_failures() {
    let mut rig = Rig::playing(&[1, 2, 3, 4, 5, 6, 7]).await;
    // One more failure than what stops playback when nothing opens in between.
    for _ in 0..3 {
        rig.cmd(Cmd::Next).await;
        rig.resolve_with(Err(unresolved(false))).await;
        rig.resolve().await;
        rig.opened().await;
        assert_eq!(rig.toasts(), ["error:unplayable"]);
    }
}

#[tokio::test]
async fn an_unplayable_last_track_stays_paused_and_silences_the_previous_one() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.cmd(Cmd::Next).await;
    rig.resolve_with(Err(unresolved(false))).await;
    assert_eq!(rig.ops(), [Op::Stop]);
    let state = &rig.player.state;
    assert!(state.paused && !state.ended);
    assert_eq!(rig.shown(), Some(2));
}

#[tokio::test]
async fn a_seek_while_the_track_loads_sets_where_it_starts() {
    let mut rig = Rig::new();
    rig.pick(&[1], 0).await;
    rig.cmd(Cmd::Seek(60.0)).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 60.0)]);
}

/// mpv refuses a seek until the file is open, or applies it to the one it replaces (#455).
#[tokio::test]
async fn a_seek_while_the_file_opens_waits_for_it() {
    let mut rig = Rig::new();
    rig.pick(&[1], 0).await;
    rig.resolve().await;
    rig.cmd(Cmd::Seek(60.0)).await;
    rig.event(Event::Started(Some(rig.engine.play_id()))).await;
    rig.cmd(Cmd::Seek(90.0)).await;
    assert_eq!(rig.ops(), [play(1, 0.0)]);
    // The place asked for is shown meanwhile, not where the file starts.
    rig.at(0.0).await;
    assert_eq!(rig.player.state.time_pos, 90.0);

    rig.event(Event::Loaded).await;
    assert_eq!(rig.ops(), [Op::Seek(90.0)]);
    rig.at(91.0).await;
    assert_eq!(rig.player.state.time_pos, 91.0);
    rig.cmd(Cmd::Seek(10.0)).await;
    assert_eq!(rig.ops(), [Op::Seek(10.0)]);
}

#[tokio::test]
async fn pause_while_the_track_loads_cancels_it() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.cmd(Cmd::Next).await;
    let (request, slot) = rig.asked_current().await;
    rig.cmd(Cmd::TogglePause).await;
    let silenced = Op::Interrupt {
        paused: true,
        position: 0.0,
    };
    assert_eq!(rig.ops(), [silenced], "track 1 was still heard");
    assert!(rig.player.state.paused && !rig.player.state.loading);
    let late = Ok(Box::new((track(2), stream(TrackId(2)))));
    rig.cmd(Cmd::Resolved {
        request,
        slot,
        result: late,
    })
    .await;
    assert_eq!(rig.ops(), []);

    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(2, 0.0)]);
}

/// Nothing of the track that ended is left on the next one, paused (#455).
#[tokio::test]
async fn the_sleep_timer_leaves_the_next_track_as_new() {
    use crate::player::normalize::Normalization;

    let mut rig = Rig::with(|s| s.normalization = Normalization::Track)
        .play(&[1, 2])
        .await;
    rig.event(Event::Cached(Some(150.0))).await;
    let offers = rig.player.offer_req;
    rig.cmd(Cmd::SetSleepTimer(Some(SleepRequest::EndOfTrack)))
        .await;
    rig.ended().await;
    let state = &rig.player.state;
    assert!(state.paused);
    assert_eq!((state.normalization, state.cached), (None, 0.0));
    assert_eq!(rig.shown(), Some(2));
    assert_ne!(rig.player.offer_req, offers, "an offer on its way is late");
}

#[tokio::test]
async fn an_engine_that_refuses_the_track_leaves_it_paused() {
    let mut rig = Rig::new();
    rig.engine.refuse_play();
    rig.pick(&[1, 2], 0).await;
    rig.resolve().await;
    assert_eq!(rig.toasts(), ["error"]);
    assert!(rig.player.state.paused);
    assert!(!rig.player.loaded);
}

#[tokio::test]
async fn without_an_engine_a_pick_says_why_and_asks_tidal_nothing() {
    let mut rig = Rig::new();
    rig.player.engine = Err("mpv is missing".into());
    rig.pick(&[1], 0).await;
    assert_eq!(rig.toasts(), ["error"]);
    assert!(!rig.player.state.loading);
    assert!(rig.player.resolve_task.is_none());
}

/// What the engine says of its buffering is the replaced file's until the new one is open (#534).
#[tokio::test]
async fn the_buffering_of_the_track_left_is_not_the_next_ones() {
    let mut rig = Rig::playing(&[1, 2, 3]).await;
    rig.event(Event::Buffering(true)).await;
    assert!(rig.player.state.buffering);
    rig.cmd(Cmd::Next).await;
    assert!(!rig.player.state.buffering);
    rig.event(Event::Buffering(true)).await;
    rig.resolve().await;
    assert!(!rig.player.state.buffering);
    assert!(!rig.player.stall_watched());
    rig.event(Event::Buffering(false)).await;
    rig.opened().await;
    assert!(!rig.player.state.buffering);

    // Said before the file is open, and still true then: it is the new one's.
    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.event(Event::Buffering(true)).await;
    assert!(!rig.player.state.buffering);
    rig.opened().await;
    assert!(rig.player.state.buffering);
}

/// The same track twice in a row, the second one's first position coming late (#534).
#[tokio::test]
async fn the_same_track_again_is_a_new_listen() {
    let mut rig = Rig::preloaded(&[1, 1]).await;
    assert!(!rig.player.listen.announce(TrackId(1)), "already announced");
    rig.event(Event::Advanced).await;
    rig.at(8.0).await;
    rig.at(9.0).await;
    assert_eq!(rig.player.listen.listened(), 1.0);
}
