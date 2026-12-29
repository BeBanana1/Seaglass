//! Blind test in the actor (`blind/`): the clip in the engine, and the guests of a Jam.

use tokio::sync::oneshot;

use super::*;
use crate::player::blind::{Answer, BlindCmd, Mode, Party, Phase, Refusal};

/// Shorter than the clip (15 s).
const SHORT: f64 = 10.0;

/// First round of a game played with the guests of a Jam, being resolved. The tracks last
/// `duration`.
async fn game(duration: f64) -> Rig {
    let mut rig = Rig::new();
    let tracks: Vec<Track> = (1..=6)
        .map(|id| Track {
            duration: duration as u32,
            ..track(id)
        })
        .collect();
    rig.player.tidal.cache.insert_all(&tracks);
    let (reply, started) = oneshot::channel();
    rig.cmd(Cmd::BlindTest(BlindCmd::Start {
        tracks: tracks.iter().map(|t| t.id).collect(),
        mode: Mode::Typing,
        rounds: 3,
        title: "Mix".into(),
        party: Party {
            jam: true,
            host_plays: true,
        },
        reply,
    }))
    .await;
    started.await.unwrap().unwrap();
    rig
}

/// Léa answers for the `dealt`th track of the game.
async fn guest_answers(rig: &mut Rig, dealt: Option<usize>) -> Result<u32, Refusal> {
    let (reply, answered) = oneshot::channel();
    rig.cmd(Cmd::BlindTest(BlindCmd::GuestAnswer {
        key: "lea".into(),
        name: None,
        round: 1,
        dealt,
        answer: Answer::Pass,
        reply,
    }))
    .await;
    answered.await.unwrap()
}

/// Answers given before the track turned out to be unplayable were not for the next one (#455).
#[tokio::test]
async fn a_replaced_track_is_answered_again() {
    let mut rig = game(LENGTH).await;
    let first = rig.player.queue.current();
    assert_eq!(guest_answers(&mut rig, Some(1)).await, Ok(1));
    let again = guest_answers(&mut rig, Some(1)).await;
    assert_eq!(again, Err(Refusal::Duplicate));
    rig.resolve_with(Err(unresolved(false))).await;
    assert_ne!(rig.player.queue.current(), first);
    // Sent before the page knew (#461): its choice was one of the former track's.
    let late = guest_answers(&mut rig, Some(1)).await;
    assert_eq!(late, Err(Refusal::Closed));
    assert_eq!(guest_answers(&mut rig, Some(2)).await, Ok(1));
    // A page that does not say it.
    let again = guest_answers(&mut rig, None).await;
    assert_eq!(again, Err(Refusal::Duplicate));
}

/// Round of the game, and where it is in it.
async fn phase(rig: &mut Rig) -> (usize, Phase) {
    let (reply, game) = oneshot::channel();
    rig.cmd(Cmd::BlindTest(BlindCmd::Get(reply))).await;
    let game = game.await.unwrap().unwrap();
    (game.round, game.phase)
}

/// A vote to skip cast just before the game does not end a round of it (#457), even once the track
/// is shown.
#[tokio::test]
async fn a_vote_to_skip_leaves_the_game_alone() {
    let mut rig = game(LENGTH).await;
    rig.resolve().await;
    // Revealed by the host.
    rig.cmd(Cmd::Next).await;
    let shown = rig.shown().expect("revealed");
    assert_eq!(phase(&mut rig).await, (1, Phase::Revealed));
    let (skipped, answer) = oneshot::channel();
    let id = TrackId(shown);
    rig.cmd(Cmd::SkipTrack { id, skipped }).await;
    assert!(!answer.await.unwrap());
    assert_eq!(rig.shown(), Some(shown));
    assert_eq!(phase(&mut rig).await, (1, Phase::Revealed));
}

/// The track ends before its clip does (#455): same as the end of a clip.
#[tokio::test]
async fn a_track_shorter_than_the_clip_waits_for_the_answers() {
    let mut rig = game(SHORT).await;
    let id = rig.player.queue.current().unwrap().0;
    rig.resolve().await;
    rig.opened().await;
    rig.at(SHORT).await;
    rig.ops();
    rig.event(Event::Ended(End::Eof)).await;
    assert_eq!(rig.ops(), [Op::SetPaused(true)]);
    let state = &rig.player.state;
    assert!(state.paused && !state.ended);
    assert!(rig.player.masks_track());
    assert!(rig.player.blind_reveal_pending(), "revealed by itself");

    // Play listens to it again.
    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(id, 0.0)]);
    assert!(rig.player.masks_track());
}

/// Another device took over during the load (#455): Play starts the clip, not the track.
#[tokio::test]
async fn play_after_a_cancelled_load_starts_the_clip() {
    let mut rig = game(LENGTH).await;
    let id = rig.player.queue.current().unwrap().0;
    let start = rig.player.state.time_pos;
    assert!(start > 0.0);
    rig.cmd(Cmd::SetPaused(true)).await;
    assert!(!rig.player.state.loading);
    rig.ops();
    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(id, start)]);
    // Asked again while the file opens: it starts there anyway.
    rig.cmd(Cmd::BlindTest(BlindCmd::Replay)).await;
    assert_eq!(rig.ops(), [Op::SetPaused(false)]);
}
