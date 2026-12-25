//! Exclusive mode (`exclusive.rs`) and the output that does not open.

use super::*;

#[tokio::test]
async fn an_output_taken_by_another_app_pauses_without_leaving_exclusive_mode() {
    let mut rig = Rig::with(|s| s.exclusive = true).play(&[1, 2]).await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.ops();
    rig.event(Event::Ended(End::OutputFailed)).await;
    assert_eq!(rig.ops(), [Op::Stop]);
    assert_eq!(rig.toasts(), ["error"]);
    let state = &rig.player.state;
    assert!(state.paused && state.exclusive && !state.next_ready);
    assert_eq!(rig.shown(), Some(1));

    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, NEAR_END)]);
}

#[tokio::test]
async fn shared_the_chosen_device_gives_way_to_the_default_one() {
    use crate::mpv::AudioDevice;

    let chosen = AudioDevice {
        id: "wasapi/{dac}".into(),
        name: "DAC".into(),
    };
    let mut rig = Rig::with(|s| s.audio_device = Some(chosen))
        .play(&[1])
        .await;
    rig.at(50.0).await;
    rig.event(Event::Ended(End::OutputFailed)).await;
    assert_eq!(rig.ops(), [Op::OutputDevice("auto".into())]);
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 50.0)]);
}

#[cfg(windows)]
#[tokio::test]
async fn turning_it_on_suspends_normalization() {
    use crate::player::normalize::Normalization;

    let mut settings = PlaybackSettings {
        normalization: Normalization::Track,
        ..PlaybackSettings::default()
    };
    let mut rig = Rig::with(|s| *s = settings.clone()).play(&[1]).await;
    assert_eq!(rig.player.state.normalization, Some(-6.0));

    settings.exclusive = true;
    rig.cmd(Cmd::SetPlaybackSettings(settings.clone())).await;
    let ops = rig.ops();
    assert!(ops.contains(&Op::Exclusive(true)));
    assert!(ops.contains(&Op::CurrentFilters(Filters::default())));
    assert_eq!(rig.player.state.normalization, None);

    settings.exclusive = false;
    rig.cmd(Cmd::SetPlaybackSettings(settings)).await;
    assert!(rig.ops().contains(&Op::Exclusive(false)));
    assert_eq!(rig.player.state.normalization, Some(-6.0));
}
