//! One stream per account (`takeover.rs`).

use super::*;
use crate::tidal::models::PlaybackTaken;

async fn taken(rig: &mut Rig) {
    let device = Some("Android".into());
    rig.cmd(Cmd::PlaybackTaken(PlaybackTaken { device })).await;
}

#[tokio::test]
async fn the_other_devices_pause_once_something_really_plays() {
    let mut rig = Rig::new();
    rig.pick(&[1, 2], 0).await;
    assert_eq!(rig.claims(), []);
    rig.resolve().await;
    assert_eq!(rig.claims(), [Playback::Claim]);
}

#[tokio::test]
async fn a_track_that_cannot_play_pauses_nobody() {
    let mut rig = Rig::new();
    rig.pick(&[1], 0).await;
    rig.resolve_with(Err(unresolved(false))).await;
    assert_eq!(rig.claims(), []);
}

#[tokio::test]
async fn moving_on_by_itself_claims_nothing() {
    let mut rig = Rig::preloaded(&[1, 2, 3]).await;
    rig.event(Event::Advanced).await;
    assert_eq!(rig.claims(), [], "gapless");
    rig.opened().await;
    rig.ended().await;
    rig.resolve().await;
    assert_eq!(rig.claims(), [Playback::Stopped, Playback::Playing]);
}

#[tokio::test]
async fn pause_then_play_claims_again() {
    let mut rig = Rig::playing(&[1]).await;
    rig.cmd(Cmd::TogglePause).await;
    rig.event(Event::Paused(true)).await;
    assert_eq!(rig.claims(), [Playback::Stopped]);
    rig.cmd(Cmd::TogglePause).await;
    rig.event(Event::Paused(false)).await;
    assert_eq!(rig.claims(), [Playback::Claim]);
}

#[tokio::test]
async fn another_device_that_plays_pauses_this_one() {
    let mut rig = Rig::playing(&[1]).await;
    taken(&mut rig).await;
    assert_eq!(rig.ops(), [Op::SetPaused(true)]);
    assert_eq!(rig.toasts(), ["info"]);
    rig.event(Event::Paused(true)).await;
    assert_eq!(rig.claims(), [Playback::Stopped]);
    // Nothing plays here anymore: no second message.
    taken(&mut rig).await;
    assert_eq!(rig.ops(), []);
    assert_eq!(rig.toasts(), [""; 0]);
}

/// What was only about to play would have started over the other device (#455).
#[tokio::test]
async fn another_device_that_plays_stops_what_is_about_to_play() {
    let mut loading = Rig::playing(&[1, 2]).await;
    loading.cmd(Cmd::Next).await;
    let mut retrying = Rig::playing(&[1]).await;
    retrying.event(Event::Ended(End::Network(None))).await;
    let mut radio = Rig::with(|s| s.auto_radio = true).play(&[1]).await;
    radio.at(NEAR_END).await;
    radio.ended().await;

    for (what, mut rig) in [("load", loading), ("try", retrying), ("radio", radio)] {
        rig.forget();
        taken(&mut rig).await;
        assert!(!rig.player.will_play(), "{what}");
        assert!(rig.player.state.paused, "{what}");
        assert_eq!(rig.toasts(), ["info"], "{what}");
        let ops = rig.ops();
        assert!(
            matches!(ops[..], [Op::Interrupt { paused: true, .. }]),
            "{what}: {ops:?}"
        );
    }
}
