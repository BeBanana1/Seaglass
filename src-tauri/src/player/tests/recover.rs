//! Engine that stops by itself (`recover.rs`).

use super::*;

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
