//! Commands and engine events reaching the right rule (`dispatch.rs`, `controls.rs`).

use tokio::sync::oneshot;

use super::*;
use crate::player::{QueuePart, Repeat};

async fn undo(rig: &mut Rig) -> bool {
    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(tx)).await;
    rx.await.unwrap()
}

fn upcoming(rig: &Rig) -> Vec<u64> {
    rig.player
        .queue_view()
        .upcoming
        .iter()
        .map(|t| t.id.0)
        .collect()
}

#[tokio::test]
async fn shuffled_play_starts_anywhere_and_keeps_every_track() {
    let mut rig = Rig::new();
    let ids: Vec<TrackId> = (1..=40).map(TrackId).collect();
    rig.cmd(Cmd::PlayTracks {
        ids,
        start: 0,
        shuffle: Some(true),
        source: None,
    })
    .await;
    assert!(rig.player.state.shuffle);
    let mut heard = upcoming(&rig);
    heard.push(rig.shown().unwrap());
    assert_ne!(heard[..5], [2, 3, 4, 5, 6]);
    heard.sort_unstable();
    assert_eq!(heard, (1..=40).collect::<Vec<_>>());
}

#[tokio::test]
async fn a_cleared_queue_comes_back_unless_it_changed_since() {
    let mut rig = Rig::playing(&[1, 2, 3]).await;
    rig.cmd(Cmd::ClearQueue).await;
    assert_eq!(upcoming(&rig), [0; 0]);
    assert!(undo(&mut rig).await);
    assert_eq!(upcoming(&rig), [2, 3]);
    assert!(!undo(&mut rig).await, "once");

    rig.cmd(Cmd::ClearQueue).await;
    rig.cmd(Cmd::AddToQueue(TrackId(9))).await;
    assert!(!undo(&mut rig).await);
}

#[tokio::test]
async fn a_queue_row_is_played_only_if_it_is_still_that_track() {
    let mut rig = Rig::playing(&[1, 2, 3]).await;
    let row = |index, id| Cmd::PlayFromQueue {
        part: QueuePart::Upcoming,
        index,
        id: TrackId(id),
    };
    rig.cmd(row(0, 3)).await;
    assert_eq!(rig.shown(), Some(1));
    rig.cmd(row(1, 3)).await;
    assert_eq!(rig.shown(), Some(3));
}

/// The guests' vote (#457) skips the track they voted for, never the one that follows it.
#[tokio::test]
async fn a_vote_skips_only_the_track_it_was_for() {
    async fn skip(rig: &mut Rig, id: u64) -> bool {
        let (skipped, answer) = oneshot::channel();
        let id = TrackId(id);
        rig.cmd(Cmd::SkipTrack { id, skipped }).await;
        answer.await.unwrap()
    }
    let mut rig = Rig::playing(&[1, 2]).await;
    // The host changed track while the last vote was on its way.
    rig.cmd(Cmd::Next).await;
    assert!(!skip(&mut rig, 1).await);
    rig.resolve().await;
    assert_eq!(rig.shown(), Some(2));
    assert!(!skip(&mut rig, 2).await, "nothing after it");
    rig.cmd(Cmd::AddToQueue(TrackId(3))).await;
    assert!(skip(&mut rig, 2).await);
    rig.resolve().await;
    assert_eq!(rig.shown(), Some(3));
}

#[tokio::test]
async fn previous_restarts_the_track_then_goes_back() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(30.0).await;
    rig.ops();
    rig.cmd(Cmd::Previous).await;
    assert_eq!(rig.ops(), [Op::Seek(0.0), Op::SetPaused(false)]);
    rig.cmd(Cmd::Previous).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 0.0)]);
}

/// Loaded at its end, the last track would end again at once.
#[tokio::test]
async fn play_after_the_end_of_the_queue_starts_the_last_track_over() {
    for play_cmd in [Cmd::TogglePause, Cmd::SetPaused(false)] {
        let mut rig = Rig::playing(&[1]).await;
        rig.ended().await;
        assert!(rig.player.state.ended);
        rig.cmd(play_cmd).await;
        rig.resolve().await;
        assert_eq!(rig.ops(), [play(1, 0.0)]);
        assert!(!rig.player.state.ended);
    }
}

/// A place chosen on the bar once the queue has ended is where Play starts.
#[tokio::test]
async fn play_after_the_end_of_the_queue_starts_where_the_user_moved_to() {
    let mut rig = Rig::playing(&[1]).await;
    rig.ended().await;
    rig.cmd(Cmd::Seek(42.0)).await;
    // Until then, still nothing plays: the remote and the guests keep Play (#404).
    assert!(rig.player.state.waits_for_play());
    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 42.0)]);
    assert!(!rig.player.state.waits_for_play());
}

async fn handed_off(rig: &mut Rig) -> f64 {
    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::TakeHandoff(tx)).await;
    rx.await.unwrap().unwrap().position
}

/// At its end over there too, the track would end again at once (#455).
#[tokio::test]
async fn a_queue_that_is_over_is_handed_off_at_the_start_of_its_last_track() {
    let mut rig = Rig::playing(&[1]).await;
    rig.at(LENGTH - 0.5).await;
    assert_eq!(handed_off(&mut rig).await, LENGTH - 0.5, "still playing");

    let mut rig = Rig::playing(&[1]).await;
    rig.ended().await;
    assert_eq!(handed_off(&mut rig).await, 0.0);
}

/// The engine closes the file (#435): the length shown, and the one the play log ends at, hold.
#[tokio::test]
async fn an_unavailable_duration_changes_nothing() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.event(Event::Duration(None)).await;
    assert_eq!(rig.player.state.duration, LENGTH);
    rig.at(NEAR_END).await;
    assert!(rig.player.preloading, "the next track is still preloaded");
}

#[tokio::test]
async fn a_seek_stays_within_the_track() {
    let mut rig = Rig::playing(&[1]).await;
    rig.cmd(Cmd::Seek(LENGTH + 50.0)).await;
    rig.cmd(Cmd::Seek(-3.0)).await;
    rig.cmd(Cmd::Seek(f64::NAN)).await;
    assert_eq!(rig.ops(), [Op::Seek(LENGTH), Op::Seek(0.0)]);
}

/// Position and duration only hold for a loaded track.
#[tokio::test]
async fn an_engine_at_rest_does_not_erase_the_position() {
    let mut rig = Rig::playing(&[1]).await;
    rig.at(42.0).await;
    rig.cmd(Cmd::Next).await;
    rig.event(Event::Paused(true)).await;
    rig.event(Event::Ended(End::Error(None))).await;
    assert!(!rig.player.loaded);
    rig.event(Event::Position(None)).await;
    rig.event(Event::Duration(None)).await;
    assert_eq!(rig.player.state.time_pos, 42.0);
    assert_eq!(rig.player.state.duration, LENGTH);
}

#[tokio::test]
async fn repeat_one_loops_in_the_engine_and_drops_the_preloaded_track() {
    let mut rig = Rig::preloaded(&[1, 2]).await;
    rig.cmd(Cmd::SetRepeat(Repeat::One)).await;
    assert_eq!(rig.ops(), [Op::LoopCurrent(true), Op::RemoveNext]);
    rig.cmd(Cmd::SetRepeat(Repeat::Off)).await;
    assert_eq!(rig.ops(), [Op::LoopCurrent(false)]);
}

#[tokio::test]
async fn new_filters_reach_the_current_track_and_the_next_one() {
    use crate::player::normalize::Normalization;

    let mut rig = Rig::preloaded(&[1, 2]).await;
    let settings = PlaybackSettings {
        normalization: Normalization::Track,
        ..PlaybackSettings::default()
    };
    rig.cmd(Cmd::SetPlaybackSettings(settings)).await;
    let filters = Filters {
        gain: Some(-6.0),
        eq: None,
    };
    let ops = rig.ops();
    assert!(ops.contains(&Op::CurrentFilters(filters.clone())));
    assert!(ops.contains(&Op::RemoveNext), "loaded without its gain");
    rig.at(NEAR_END + 1.0).await;
    rig.resolve_next().await;
    let expected = Op::Preload {
        url: url(2),
        filters,
        media: Some(MediaInfo::of(&track(2))),
    };
    assert_eq!(rig.ops(), [expected]);
}
