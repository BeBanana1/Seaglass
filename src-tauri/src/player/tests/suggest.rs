//! Suggestions mixed into a list (`suggest.rs`).

use tokio::sync::oneshot;

use super::*;
use crate::player::queue::{Offered, Repeat, SuggestionsFor};
use crate::player::sleep::SleepRequest;
use crate::player::source::PlaySource;

/// Well before the preload, late enough for a request in the middle of a list.
const HEARD: f64 = 10.0;

fn playlist(uuid: &str) -> Option<PlaySource> {
    Some(PlaySource::Playlist {
        uuid: uuid.into(),
        title: "Road".into(),
    })
}

/// A list of 8 (1 to 8), played in order from its track `start`.
async fn pick(rig: &mut Rig, start: u64, source: Option<PlaySource>) {
    rig.cmd(Cmd::PlayTracks {
        ids: (1..=8).map(TrackId).collect(),
        start: start as usize - 1,
        shuffle: None,
        source,
    })
    .await;
}

/// The list just started, with suggestions or not; nothing is loaded yet.
async fn started(suggestions: bool) -> Rig {
    let mut rig = Rig::new();
    rig.cmd(Cmd::SetSuggestions(suggestions)).await;
    pick(&mut rig, 1, None).await;
    rig
}

/// The current track is heard for a while.
async fn heard(rig: &mut Rig) {
    rig.resolve().await;
    rig.opened().await;
    rig.at(HEARD).await;
}

/// Third track of the list, heard for a while: a suggestion is due, `reserve` was offered.
async fn due(suggestions: bool, reserve: &[u64]) -> Rig {
    let mut rig = started(suggestions).await;
    if suggestions {
        arrives(&mut rig, Ok(reserve)).await;
    }
    for _ in 0..2 {
        rig.cmd(Cmd::Next).await;
    }
    heard(&mut rig).await;
    rig
}

/// Same, with track 20 suggested next.
async fn suggested() -> Rig {
    let mut rig = due(true, &[20]).await;
    assert_eq!(pending(&rig), Some(20));
    rig.forget();
    rig
}

fn pending(rig: &Rig) -> Option<u64> {
    rig.player.queue.suggestion().map(|id| id.0)
}

/// Requests sent so far.
fn asked(rig: &Rig) -> u64 {
    rig.player.suggestions.req
}

/// The answer to the last request arrives.
async fn arrives(rig: &mut Rig, result: Result<&[u64], ()>) {
    let wanted = asked(rig);
    let cmd = rig
        .sent(|cmd| matches!(cmd, Cmd::SuggestionsResolved { request, .. } if *request == wanted))
        .await;
    let Cmd::SuggestionsResolved { request, seed, .. } = cmd else {
        unreachable!()
    };
    answer(rig, request, seed, result).await;
}

async fn answer(rig: &mut Rig, request: u64, seed: TrackId, result: Result<&[u64], ()>) {
    let result = match result {
        Ok(ids) => Ok(Offered {
            tracks: ids.iter().copied().map(TrackId).collect(),
            radio: true,
        }),
        Err(()) => Err("refused".into()),
    };
    rig.cmd(Cmd::SuggestionsResolved {
        request,
        seed,
        result,
    })
    .await;
}

async fn undo(rig: &mut Rig) -> bool {
    let (tx, rx) = oneshot::channel();
    rig.cmd(Cmd::RestoreQueue(tx)).await;
    rx.await.unwrap()
}

fn queue(rig: &Rig) -> Value {
    rig.emitted.take("queue-state").pop().unwrap()
}

#[tokio::test]
async fn it_plays_gaplessly_after_the_third_track() {
    let mut rig = due(true, &[20]).await;
    let view = queue(&rig);
    assert_eq!(view["upcoming"][0]["id"], 20);
    assert_eq!(view["suggestedNext"], true);
    assert_eq!(view["suggestedNow"], false);
    rig.forget();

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

/// "Shuffle" on the page of the album that plays in order: what was heard until then does not
/// count.
#[tokio::test]
async fn an_album_shuffled_from_its_page_starts_the_count_again() {
    let mut rig = Rig::new();
    rig.cmd(Cmd::SetSuggestions(true)).await;
    let album = Some(PlaySource::Album {
        id: 1,
        title: "Tidewater".into(),
    });
    pick(&mut rig, 1, album.clone()).await;
    rig.cmd(Cmd::PlayTracks {
        ids: (1..=8).map(TrackId).collect(),
        start: 0,
        shuffle: Some(true),
        source: album,
    })
    .await;
    arrives(&mut rig, Ok(&[20])).await;
    rig.cmd(Cmd::Next).await;
    assert_eq!(pending(&rig), None, "on the second track");
    rig.cmd(Cmd::Next).await;
    assert_eq!(pending(&rig), Some(20));
}

/// Next pressed again and again, no track ever loaded (#437).
#[tokio::test]
async fn skipping_quickly_brings_them_too() {
    let mut rig = started(true).await;
    assert_eq!(asked(&rig), 1, "as soon as the list starts");
    arrives(&mut rig, Ok(&[20, 21])).await;
    let mut played = Vec::new();
    for _ in 0..8 {
        rig.cmd(Cmd::Next).await;
        played.push(rig.player.queue.current().unwrap().0);
    }
    let suggestions: Vec<usize> = (0..8).filter(|&i| played[i] >= 20).collect();
    assert_eq!(suggestions, [2, 6], "{played:?}");
    assert_eq!(asked(&rig), 1, "tracks skipped cost no request");
}

/// Tracks picked one after the other in the same playlist (#437).
#[tokio::test]
async fn picking_tracks_of_the_list_brings_them_too() {
    let mut rig = Rig::new();
    rig.cmd(Cmd::SetSuggestions(true)).await;
    pick(&mut rig, 5, playlist("a")).await;
    arrives(&mut rig, Ok(&[20, 21])).await;
    pick(&mut rig, 2, playlist("a")).await;
    assert_eq!(pending(&rig), None);
    pick(&mut rig, 6, playlist("a")).await;
    assert!(pending(&rig).is_some());
    assert_eq!(asked(&rig), 1);

    pick(&mut rig, 6, playlist("b")).await;
    assert_eq!(pending(&rig), None);
    assert_eq!(asked(&rig), 2, "another list");
}

#[tokio::test]
async fn a_track_unknown_to_the_cache_is_left_out() {
    let mut rig = due(true, &[999]).await;
    assert_eq!(pending(&rig), None);
    arrives(&mut rig, Ok(&[999, 20])).await;
    assert_eq!(pending(&rig), Some(20));
}

/// The metadata of a track offered now is still there when it is suggested, later.
#[tokio::test]
async fn the_reserve_stays_in_the_cache() {
    let mut rig = started(true).await;
    arrives(&mut rig, Ok(&[20])).await;
    let others: Vec<Track> = (1000..22_000).map(track).collect();
    rig.player.tidal.cache.insert_all(&others);
    assert!(rig.player.tidal.cache.get(TrackId(21)).is_none());
    for _ in 0..2 {
        rig.cmd(Cmd::Next).await;
    }
    assert_eq!(pending(&rig), Some(20));
}

/// A list shuffled from its page, without ever turning suggestions on.
#[tokio::test]
async fn there_are_none_until_they_are_chosen() {
    let mut rig = due(false, &[]).await;
    assert!(!rig.player.state.suggestions);
    rig.cmd(Cmd::SetShuffle(true)).await;
    assert_eq!(asked(&rig), 0);
}

#[tokio::test]
async fn a_failure_is_silent_and_a_later_track_asks_again() {
    let mut rig = started(true).await;
    arrives(&mut rig, Err(())).await;
    heard(&mut rig).await;
    assert_eq!(asked(&rig), 1, "once per track");
    assert_eq!(rig.toasts(), [""; 0]);

    rig.cmd(Cmd::Next).await;
    rig.resolve().await;
    rig.opened().await;
    rig.at(2.0).await;
    assert_eq!(asked(&rig), 1, "barely started");
    rig.at(HEARD).await;
    assert_eq!(asked(&rig), 2);
    rig.cmd(Cmd::Next).await;
    // It comes during the next track, after which one is due.
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(pending(&rig), Some(20));
}

#[tokio::test]
async fn a_late_answer_leaves_the_preloaded_track_alone() {
    let mut rig = started(true).await;
    for _ in 0..2 {
        rig.cmd(Cmd::Next).await;
    }
    heard(&mut rig).await;
    rig.at(NEAR_END).await;
    let next = rig.resolve_next().await;
    rig.forget();
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(pending(&rig), None);
    assert_eq!(rig.ops(), []);
    rig.event(Event::Advanced).await;
    assert_eq!(rig.shown(), Some(next));
    assert_eq!(pending(&rig), Some(20), "after the next one");
}

#[tokio::test]
async fn an_answer_for_another_list_is_ignored() {
    let mut rig = started(true).await;
    let (request, seed) = (asked(&rig), rig.player.queue.current().unwrap());
    pick(&mut rig, 3, None).await;
    assert_eq!(asked(&rig), 2);
    answer(&mut rig, request, seed, Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion_reserve(), []);

    // Same thing when the new list takes none, and so asks for nothing.
    let mut rig = started(true).await;
    let (request, seed) = (asked(&rig), rig.player.queue.current().unwrap());
    pick(&mut rig, 1, Some(mix())).await;
    answer(&mut rig, request, seed, Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion_reserve(), []);
}

#[tokio::test]
async fn a_list_that_repeats_keeps_its_pace() {
    let mut rig = Rig::new();
    rig.cmd(Cmd::SetSuggestions(true)).await;
    rig.pick(&[1, 2, 3], 0).await;
    rig.cmd(Cmd::SetRepeat(Repeat::All)).await;
    let offered: Vec<u64> = (20..60).collect();
    arrives(&mut rig, Ok(&offered)).await;
    let mut answered = asked(&rig);
    let mut played = Vec::new();
    for _ in 0..16 {
        played.push(rig.player.queue.current().unwrap().0);
        heard(&mut rig).await;
        if asked(&rig) > answered {
            answered = asked(&rig);
            arrives(&mut rig, Ok(&offered)).await;
        }
        rig.cmd(Cmd::Next).await;
    }
    for round in played.chunks(4) {
        assert_eq!(round[..3], [1, 2, 3], "{played:?}");
        assert!(round[3] >= 20, "{played:?}");
    }
    assert!(answered <= 5, "one request per suggestion: {answered}");
}

#[tokio::test]
async fn it_leaves_undo_alone() {
    let mut rig = started(true).await;
    arrives(&mut rig, Ok(&[20])).await;
    rig.cmd(Cmd::Next).await;
    rig.cmd(Cmd::Enqueue {
        ids: vec![TrackId(30), TrackId(31)],
        next: false,
    })
    .await;
    rig.cmd(Cmd::RemoveFromQueue(1)).await;
    rig.cmd(Cmd::RemoveFromQueue(0)).await;
    assert!(undo(&mut rig).await);
    rig.cmd(Cmd::RemoveFromQueue(0)).await;
    rig.cmd(every(2)).await;
    assert_eq!(pending(&rig), Some(20));

    assert!(undo(&mut rig).await);
    assert_eq!(
        rig.player.queue.manual().collect::<Vec<_>>(),
        [TrackId(30)],
        "the user's queue comes back"
    );
    assert_eq!(pending(&rig), None, "and first");
}

#[tokio::test]
async fn a_sleep_timer_on_the_end_adds_nothing() {
    for (timer, comes) in [
        (SleepRequest::EndOfTrack, false),
        (SleepRequest::EndOfContext, false),
        (SleepRequest::Minutes { minutes: 30 }, true),
    ] {
        let mut rig = started(true).await;
        arrives(&mut rig, Ok(&[20])).await;
        rig.cmd(Cmd::Next).await;
        rig.cmd(Cmd::SetSleepTimer(Some(timer))).await;
        rig.cmd(every(1)).await;
        assert_eq!(pending(&rig).is_some(), comes, "{timer:?}");
    }
}

#[tokio::test]
async fn removed_it_can_come_back() {
    let mut rig = suggested().await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::RemoveSuggestion(TrackId(21))).await;
    assert_eq!(pending(&rig), Some(20));
    rig.cmd(Cmd::RemoveSuggestion(TrackId(20))).await;
    assert_eq!(pending(&rig), None);
    assert_eq!(rig.ops(), [Op::RemoveNext]);

    assert!(undo(&mut rig).await);
    assert_eq!(pending(&rig), Some(20));
}

#[tokio::test]
async fn turned_off_neither_a_request_nor_undo_brings_one() {
    let mut rig = started(true).await;
    let (request, seed) = (asked(&rig), rig.player.queue.current().unwrap());
    rig.cmd(Cmd::SetSuggestions(false)).await;
    assert!(rig.player.suggestion_task.is_none(), "it is aborted");
    answer(&mut rig, request, seed, Ok(&[20])).await;
    assert_eq!(rig.player.queue.suggestion_reserve(), []);
    let before = asked(&rig);
    heard(&mut rig).await;
    assert_eq!(asked(&rig), before);
    // On again: the same track asks again.
    rig.cmd(Cmd::SetSuggestions(true)).await;
    assert_eq!(asked(&rig), before + 1);

    let mut rig = suggested().await;
    rig.cmd(Cmd::RemoveSuggestion(TrackId(20))).await;
    rig.cmd(Cmd::SetSuggestions(false)).await;
    assert!(!undo(&mut rig).await);
    assert_eq!(pending(&rig), None);
}

fn every(tracks: u32) -> Cmd {
    Cmd::SetPlaybackSettings(PlaybackSettings {
        suggestion_interval: tracks.try_into().unwrap(),
        ..PlaybackSettings::default()
    })
}

#[tokio::test]
async fn the_interval_applies_to_the_list_that_plays() {
    let mut rig = started(true).await;
    rig.cmd(every(5)).await;
    arrives(&mut rig, Ok(&[20])).await;
    for _ in 0..2 {
        rig.cmd(Cmd::Next).await;
    }
    assert_eq!(pending(&rig), None, "third track of five");
    let requests = asked(&rig);
    rig.cmd(every(4)).await;
    assert_eq!(pending(&rig), None);
    rig.cmd(every(2)).await;
    assert_eq!(pending(&rig), Some(20));
    // Going through several numbers in a row costs no request.
    assert_eq!(asked(&rig), requests);
}

/// A queue restored at launch asks for nothing until it plays.
#[tokio::test]
async fn a_queue_at_rest_asks_for_nothing() {
    let queue = started(true).await.player.queue;
    let mut rig = Rig::new();
    rig.player.queue = queue;
    rig.player.queue.set_context(
        (1..=8).map(TrackId).collect(),
        0,
        None,
        &mut StdRng::seed_from_u64(1),
    );
    rig.cmd(every(2)).await;
    assert_eq!(asked(&rig), 0);
    rig.cmd(Cmd::TogglePause).await;
    assert_eq!(asked(&rig), 1);
}

#[tokio::test]
async fn shuffle_leaves_them_as_they_are() {
    let mut rig = suggested().await;
    for on in [true, false] {
        rig.cmd(Cmd::SetShuffle(on)).await;
        assert_eq!(pending(&rig), Some(20));
        assert!(rig.player.state.suggestions);
    }
}

#[tokio::test]
async fn choosing_them_leaves_the_loaded_track_alone() {
    let mut rig = due(false, &[]).await;
    rig.at(NEAR_END).await;
    let next = rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::SetSuggestions(true)).await;
    assert_eq!(rig.ops(), []);
    rig.event(Event::Advanced).await;
    assert_eq!(rig.shown(), Some(next));
    assert_eq!(asked(&rig), 1);
}

#[tokio::test]
async fn turned_off_the_loaded_one_goes_away() {
    let mut rig = suggested().await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.forget();
    rig.cmd(Cmd::SetSuggestions(false)).await;
    assert_eq!(rig.ops(), [Op::RemoveNext]);
    assert_eq!(queue(&rig)["suggestedNext"], false);
}

fn mix() -> PlaySource {
    PlaySource::Mix {
        id: "a".into(),
        title: "Mix".into(),
    }
}

fn album() -> PlaySource {
    PlaySource::Album {
        id: 1,
        title: "Tidewater".into(),
    }
}

/// A mix is made of suggestions already, and the tracks of an album follow each other (#438): none
/// there unless they are turned on for it, which changes nothing to the next list (#475).
#[tokio::test]
async fn a_mix_and_an_album_in_order_have_their_own_choice() {
    for (source, only) in [
        (mix(), SuggestionsFor::Mix),
        (album(), SuggestionsFor::Album),
    ] {
        for general in [true, false] {
            let mut rig = Rig::new();
            rig.cmd(Cmd::SetSuggestions(general)).await;
            pick(&mut rig, 1, Some(source.clone())).await;
            heard(&mut rig).await;
            assert!(!rig.player.state.suggestions);
            assert_eq!(rig.player.state.suggestions_only_for, Some(only));
            assert_eq!(asked(&rig), 0);

            rig.cmd(Cmd::SetSuggestions(true)).await;
            assert!(rig.player.state.suggestions);
            assert_eq!(asked(&rig), 1, "at once, in the middle of a track");
            arrives(&mut rig, Ok(&[20])).await;
            for _ in 0..2 {
                rig.cmd(Cmd::Next).await;
            }
            assert_eq!(pending(&rig), Some(20));

            pick(&mut rig, 1, None).await;
            assert_eq!(rig.player.state.suggestions, general);
            assert_eq!(rig.player.state.suggestions_only_for, None);
        }
    }
}

/// "Now playing" says why the track plays (#476), only as long as its list does.
#[tokio::test]
async fn a_suggestion_names_its_list() {
    let mut rig = Rig::new();
    pick(&mut rig, 1, Some(album())).await;
    rig.cmd(Cmd::SetSuggestions(true)).await;
    arrives(&mut rig, Ok(&[20])).await;
    for _ in 0..2 {
        rig.cmd(Cmd::Next).await;
    }
    assert_eq!(queue(&rig)["suggestedFrom"], Value::Null);
    rig.cmd(Cmd::Next).await;
    let view = queue(&rig);
    assert_eq!(view["suggestedNow"], true);
    assert_eq!(view["source"], Value::Null);
    assert_eq!(view["suggestedFrom"]["title"], "Tidewater");

    pick(&mut rig, 1, playlist("a")).await;
    rig.cmd(Cmd::Previous).await;
    let view = queue(&rig);
    assert_eq!(view["suggestedNow"], true);
    assert_eq!(view["suggestedFrom"], Value::Null);
}

/// The same in an automatic radio, whose name comes from its starting track.
#[tokio::test]
async fn a_suggestion_names_the_automatic_radio() {
    let mut rig = Rig::new();
    rig.pick(&[1], 0).await;
    let radio: Vec<TrackId> = (2..=8).map(TrackId).collect();
    assert!(rig.player.queue.extend_with_radio(TrackId(1), &radio));
    rig.cmd(every(1)).await;
    rig.cmd(Cmd::SetSuggestions(true)).await;
    arrives(&mut rig, Ok(&[20])).await;
    assert_eq!(pending(&rig), Some(20));
    rig.cmd(Cmd::Next).await;
    let view = queue(&rig);
    assert_eq!(view["suggestedFrom"]["kind"], "radio");
    assert_eq!(view["suggestedFrom"]["id"], 1);
}
