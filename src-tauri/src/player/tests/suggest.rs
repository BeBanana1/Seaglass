//! Suggestions mixed into a shuffled list (`suggest.rs`).

use tokio::sync::oneshot;

use super::*;
use crate::player::queue::{Repeat, ShuffleMode};
use crate::player::sleep::SleepRequest;

/// Well before the preload, late enough for a request.
const HEARD: f64 = 10.0;

/// Third track of a shuffled list of 8 (1 to 8): a suggestion is due.
async fn due(enabled: bool) -> Rig {
    let mut rig = Rig::with(|s| s.shuffle_suggestions = enabled);
    rig.cmd(Cmd::PlayTracks {
        ids: (1..=8).map(TrackId).collect(),
        start: 0,
        shuffle: Some(true),
        source: None,
    })
    .await;
    for _ in 0..2 {
        rig.cmd(Cmd::Next).await;
    }
    rig.resolve().await;
    rig.opened().await;
    rig.forget();
    rig
}

/// The answer to the request arrives.
async fn arrives(rig: &mut Rig, result: Result<&[u64], ()>) {
    let wanted = rig.player.suggestions.req;
    let cmd = rig
        .sent(|cmd| matches!(cmd, Cmd::SuggestionsResolved { request, .. } if *request == wanted))
        .await;
    let Cmd::SuggestionsResolved { request, seed, .. } = cmd else {
        unreachable!()
    };
    answer(rig, request, seed, result).await;
}

async fn answer(rig: &mut Rig, request: u64, seed: TrackId, result: Result<&[u64], ()>) {
    rig.cmd(Cmd::SuggestionsResolved {
        request,
        seed,
        result: match result {
            Ok(ids) => Ok(ids.iter().copied().map(TrackId).collect()),
            Err(()) => Err("refused".into()),
        },
    })
    .await;
}

/// Same rig, with track 20 suggested next.
async fn suggested() -> Rig {
    let mut rig = due(true).await;
    rig.at(HEARD).await;
    arrives(&mut rig, Ok(&[20])).await;
    rig
}

fn queue(rig: &Rig) -> Value {
    rig.emitted.take("queue-state").pop().unwrap()
}

fn nothing_asked(rig: &Rig) -> bool {
    rig.player.suggestion_task.is_none()
}

#[tokio::test]
async fn it_plays_gaplessly_after_the_third_track() {
    let mut rig = suggested().await;
    let view = queue(&rig);
    assert_eq!(view["upcoming"][0]["id"], 20);
    assert_eq!(view["suggestedNext"], true);
    assert_eq!(view["suggestedNow"], false);

    rig.at(NEAR_END).await;
    assert_eq!(rig.resolve_next().await, 20);
    assert_eq!(rig.ops(), [preload(20)]);
    rig.event(Event::Advanced).await;
    assert_eq!(rig.shown(), Some(20));
    let view = queue(&rig);
    assert_eq!(view["suggestedNext"], false);
    assert_eq!(view["suggestedNow"], true);
    assert_eq!(view["source"], Value::Null);
    assert_eq!(view["upcoming"].as_array().unwrap().len(), 5);
    assert_eq!(rig.toasts(), [""; 0]);
}

#[tokio::test]
async fn unknown_to_the_cache_it_does_not_mark_another_track() {
    let mut rig = due(true).await;
    rig.at(HEARD).await;
    arrives(&mut rig, Ok(&[999])).await;
    assert_eq!(rig.player.queue.suggestion(), Some(TrackId(999)));
    assert_eq!(queue(&rig)["suggestedNext"], false);
}

#[tokio::test]
async fn a_track_barely_started_asks_for_nothing() {
    let mut rig = due(true).await;
    rig.at(2.0).await;
    assert!(nothing_asked(&rig));
    rig.at(HEARD).await;
    assert!(!nothing_asked(&rig));
}

#[tokio::test]
async fn it_is_off_by_default() {
    let mut rig = due(PlaybackSettings::default().shuffle_suggestions).await;
    rig.at(HEARD).await;
    assert!(nothing_asked(&rig));
}

#[tokio::test]
async fn a_failure_is_silent_and_the_next_track_asks_again() {
    let mut rig = due(true).await;
    rig.at(HEARD).await;
    let seed = rig.player.suggestions.asked;
    arrives(&mut rig, Err(())).await;
    rig.at(HEARD + 1.0).await;
    assert!(rig.cmds.try_recv().is_err(), "once per track");
    assert_eq!(rig.toasts(), [""; 0]);
    assert_eq!(rig.player.queue.suggestion(), None);

    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(HEARD).await;
    assert_ne!(rig.player.suggestions.asked, seed);
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion(), Some(TrackId(20)));
}

#[tokio::test]
async fn a_late_answer_leaves_the_preloaded_track_alone() {
    let mut rig = due(true).await;
    rig.at(HEARD).await;
    rig.at(NEAR_END).await;
    let next = rig.resolve_next().await;
    rig.forget();
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion(), None);
    assert_eq!(rig.ops(), []);
    rig.event(Event::Advanced).await;
    assert_eq!(rig.shown(), Some(next));
}

#[tokio::test]
async fn an_answer_for_another_track_is_ignored() {
    let mut rig = due(true).await;
    rig.at(HEARD).await;
    let (request, seed) = (rig.player.suggestions.req, rig.player.queue.current());
    rig.cmd(Cmd::Next).await;
    assert!(nothing_asked(&rig), "the request is aborted");
    answer(&mut rig, request, seed.unwrap(), Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion(), None);
}

/// The same track asks again the next time a suggestion is due after it.
#[tokio::test]
async fn a_list_that_repeats_keeps_its_pace() {
    let mut rig = Rig::with(|s| s.shuffle_suggestions = true);
    rig.cmd(Cmd::PlayTracks {
        ids: (1..=3).map(TrackId).collect(),
        start: 0,
        shuffle: Some(true),
        source: None,
    })
    .await;
    rig.cmd(Cmd::SetRepeat(Repeat::All)).await;
    for suggested in [20, 21, 22] {
        for _ in 0..2 {
            rig.cmd(Cmd::Next).await;
        }
        rig.resolve().await;
        rig.opened().await;
        rig.at(HEARD).await;
        arrives(&mut rig, Ok(&[suggested])).await;
        assert_eq!(rig.player.queue.suggestion(), Some(TrackId(suggested)));
        // The suggestion, then the first track again.
        rig.cmd(Cmd::Next).await;
        rig.cmd(Cmd::Next).await;
    }
}

#[tokio::test]
async fn it_leaves_undo_alone() {
    let mut rig = due(true).await;
    rig.cmd(Cmd::Enqueue {
        ids: vec![TrackId(30)],
        next: false,
    })
    .await;
    rig.at(HEARD).await;
    assert!(nothing_asked(&rig), "the user's queue comes first");
    rig.cmd(Cmd::RemoveFromQueue(0)).await;
    rig.at(HEARD + 1.0).await;
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion(), Some(TrackId(20)));

    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(tx)).await;
    assert!(rx.await.unwrap());
    assert_eq!(rig.player.queue.manual().collect::<Vec<_>>(), [TrackId(30)]);
}

#[tokio::test]
async fn a_sleep_timer_on_the_end_adds_nothing() {
    for (timer, asks) in [
        (SleepRequest::EndOfTrack, false),
        (SleepRequest::EndOfContext, false),
        (SleepRequest::Minutes { minutes: 30 }, true),
    ] {
        let mut rig = due(true).await;
        rig.cmd(Cmd::SetSleepTimer(Some(timer))).await;
        rig.at(HEARD).await;
        assert_eq!(!nothing_asked(&rig), asks, "{timer:?}");
    }
}

#[tokio::test]
async fn removed_it_can_come_back() {
    let mut rig = suggested().await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::RemoveSuggestion(TrackId(21))).await;
    assert_eq!(rig.player.queue.suggestion(), Some(TrackId(20)));
    rig.cmd(Cmd::RemoveSuggestion(TrackId(20))).await;
    assert_eq!(rig.player.queue.suggestion(), None);
    assert_eq!(rig.ops(), [Op::RemoveNext]);

    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(tx)).await;
    assert!(rx.await.unwrap());
    assert_eq!(rig.player.queue.suggestion(), Some(TrackId(20)));
}

#[tokio::test]
async fn turned_off_it_goes_away() {
    let mut rig = suggested().await;
    rig.cmd(Cmd::SetPlaybackSettings(PlaybackSettings::default()))
        .await;
    assert_eq!(rig.player.queue.suggestion(), None);
    assert_eq!(queue(&rig)["suggestedNext"], false);
    rig.at(HEARD + 1.0).await;
    assert_eq!(rig.player.queue.suggestion(), None);
}

#[tokio::test]
async fn turned_off_neither_a_request_nor_undo_brings_one() {
    let mut rig = due(true).await;
    rig.at(HEARD).await;
    assert!(!nothing_asked(&rig));
    rig.cmd(Cmd::SetPlaybackSettings(PlaybackSettings::default()))
        .await;
    assert!(nothing_asked(&rig), "the request is aborted");

    let mut rig = suggested().await;
    rig.cmd(Cmd::RemoveSuggestion(TrackId(20))).await;
    rig.cmd(Cmd::SetPlaybackSettings(PlaybackSettings::default()))
        .await;
    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(tx)).await;
    rx.await.unwrap();
    assert_eq!(rig.player.queue.suggestion(), None);
}

#[tokio::test]
async fn turning_shuffle_off_removes_it_from_the_engine() {
    let mut rig = suggested().await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::SetShuffle(false)).await;
    assert_eq!(rig.ops(), [Op::RemoveNext]);
    assert_eq!(rig.player.queue.suggestion(), None);
}

/// Position of the shuffle button, as the UI gets it.
fn button(rig: &Rig) -> (bool, Option<bool>) {
    (
        rig.player.state.shuffle,
        rig.player.state.shuffle_suggestions,
    )
}

#[tokio::test]
async fn the_button_goes_through_its_three_positions() {
    let mut rig = suggested().await;
    assert_eq!(button(&rig), (true, Some(true)));

    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::Off)).await;
    assert_eq!(button(&rig), (false, Some(true)));
    assert_eq!(rig.player.queue.suggestion(), None);

    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::On)).await;
    assert_eq!(button(&rig), (true, Some(false)));
    // Turned off then on from the system: still without suggestions.
    rig.cmd(Cmd::SetShuffle(false)).await;
    rig.cmd(Cmd::SetShuffle(true)).await;
    assert_eq!(button(&rig), (true, Some(false)));

    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::Suggestions)).await;
    assert_eq!(button(&rig), (true, Some(true)));
}

#[tokio::test]
async fn choosing_suggestions_leaves_the_loaded_track_alone() {
    let mut rig = due(true).await;
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::On)).await;
    rig.at(HEARD).await;
    assert!(nothing_asked(&rig));
    rig.at(NEAR_END).await;
    let next = rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::Suggestions)).await;
    assert_eq!(rig.ops(), []);
    rig.event(Event::Advanced).await;
    assert_eq!(rig.shown(), Some(next));
}

#[tokio::test]
async fn a_shuffle_without_suggestions_takes_the_loaded_one_away() {
    let mut rig = suggested().await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::On)).await;
    assert_eq!(rig.ops(), [Op::RemoveNext]);
    assert_eq!(queue(&rig)["suggestedNext"], false);
}

#[tokio::test]
async fn off_in_the_settings_the_button_has_two_positions() {
    let mut rig = due(false).await;
    assert_eq!(button(&rig), (true, None));
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::Off)).await;
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::On)).await;
    assert_eq!(button(&rig), (true, None));
    assert!(rig.player.queue.suggests(), "nothing was chosen");
}

/// Turned on in the settings, they are heard without looking for the player's button.
#[tokio::test]
async fn turned_on_in_the_settings_they_come_with_the_shuffle() {
    let mut rig = due(true).await;
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::On)).await;
    let on = PlaybackSettings {
        shuffle_suggestions: true,
        ..PlaybackSettings::default()
    };
    rig.cmd(Cmd::SetPlaybackSettings(on.clone())).await;
    assert_eq!(button(&rig), (true, Some(false)), "another setting saved");
    rig.cmd(Cmd::SetPlaybackSettings(PlaybackSettings::default()))
        .await;
    rig.cmd(Cmd::SetPlaybackSettings(on)).await;
    assert_eq!(button(&rig), (true, Some(true)));
}

/// "Undo" puts back what was removed, not the shuffle chosen before the setting was turned on again.
#[tokio::test]
async fn undo_keeps_the_suggestions_just_turned_on() {
    let mut rig = due(true).await;
    rig.cmd(Cmd::SetShuffleMode(ShuffleMode::On)).await;
    rig.cmd(Cmd::Enqueue {
        ids: vec![TrackId(30)],
        next: false,
    })
    .await;
    rig.cmd(Cmd::RemoveFromQueue(0)).await;
    for enabled in [false, true] {
        rig.cmd(Cmd::SetPlaybackSettings(PlaybackSettings {
            shuffle_suggestions: enabled,
            ..PlaybackSettings::default()
        }))
        .await;
    }

    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(tx)).await;
    assert!(rx.await.unwrap());
    assert_eq!(rig.player.queue.manual().collect::<Vec<_>>(), [TrackId(30)]);
    assert_eq!(button(&rig), (true, Some(true)));
}
