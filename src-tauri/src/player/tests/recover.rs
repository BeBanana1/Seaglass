//! Engine that stops by itself (`recover.rs`).

use super::*;
use crate::integrations::{NowPlaying, PlaybackStatus};

/// The engine started again, for the test to read its operations.
fn follow_engine(rig: &mut Rig) {
    rig.engine = rig.player.engine.clone().unwrap();
}

#[tokio::test]
async fn it_is_started_again_once_and_playback_goes_on() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(42.0).await;
    rig.event(Event::Stopped).await;
    assert_eq!(rig.toasts(), ["info"]);
    follow_engine(&mut rig);
    rig.ops();
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 42.0)]);

    // Again right away: the banner takes over.
    rig.event(Event::Stopped).await;
    assert_eq!(rig.toasts(), ["error"]);
    assert!(rig.player.state.mpv_issue.is_some());
    assert!(rig.player.engine.is_err());
}

/// Nothing says it to the state any more once no engine is left (#407).
#[tokio::test]
async fn stopped_for_good_nothing_plays_any_more() {
    let mut rig = Rig::playing(&[1, 2]).await;
    rig.at(42.0).await;
    rig.event(Event::Stopped).await;
    follow_engine(&mut rig);
    rig.resolve().await;
    rig.opened().await;
    rig.at(43.0).await;
    rig.event(Event::Idle(false)).await;
    rig.event(Event::Buffering(true)).await;
    rig.event(Event::Stopped).await;
    assert!(rig.player.state.paused);
    assert!(rig.player.state.idle, "no output is open anymore (#455)");
    let status = NowPlaying::from_player(&rig.player.state).status;
    assert_eq!(status, PlaybackStatus::Paused);
    assert_eq!(rig.player.state.time_pos, 43.0);
}

/// The track just asked for starts in the new engine, even picked during a pause (#407).
#[tokio::test]
async fn a_track_being_resolved_is_asked_for_again() {
    for paused in [false, true] {
        let mut rig = Rig::playing(&[1, 2]).await;
        rig.event(Event::Paused(paused)).await;
        rig.cmd(Cmd::Next).await;
        rig.event(Event::Stopped).await;
        assert_eq!(rig.toasts(), ["info"]);
        follow_engine(&mut rig);
        rig.ops();
        rig.resolve().await;
        assert_eq!(rig.ops(), [play(2, 0.0)]);
    }
}

#[tokio::test]
async fn paused_the_track_waits_for_play() {
    let mut rig = Rig::playing(&[1]).await;
    rig.at(42.0).await;
    rig.event(Event::Paused(true)).await;
    rig.event(Event::Stopped).await;
    assert!(!rig.player.state.loading);
    follow_engine(&mut rig);
    rig.ops();
    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 42.0)]);
}

#[tokio::test]
async fn stopped_on_purpose_nothing_is_said() {
    let mut rig = Rig::playing(&[1]).await;
    rig.player.launch.process.kill();
    rig.event(Event::Stopped).await;
    assert_eq!(rig.toasts(), [""; 0]);
    assert!(rig.player.engine.is_err());
}
