//! Exclusive mode (`exclusive.rs`) and the output that does not open.

use super::*;
use crate::mpv::AudioDevice;
use crate::player::normalize::Normalization;

fn dac() -> AudioDevice {
    AudioDevice {
        id: "coreaudio/dac".into(),
        name: "DAC".into(),
    }
}

fn speakers() -> AudioDevice {
    AudioDevice {
        id: "coreaudio/speakers".into(),
        name: "Speakers".into(),
    }
}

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

#[tokio::test]
async fn turning_it_on_suspends_normalization() {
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

/// macOS (#371): the system's default output is never opened in exclusive mode. The setting waits
/// for a device chosen in Settings.
#[tokio::test]
async fn where_it_needs_a_chosen_device_the_default_output_stays_shared() {
    let mut settings = PlaybackSettings {
        exclusive: true,
        normalization: Normalization::Track,
        ..PlaybackSettings::default()
    };
    let mut rig = Rig::supporting(ExclusiveSupport::ChosenDevice, |s| *s = settings.clone())
        .play(&[1])
        .await;
    assert!(!rig.player.state.exclusive);
    assert_eq!(rig.player.state.normalization, Some(-6.0));

    settings.audio_device = Some(dac());
    rig.cmd(Cmd::SetPlaybackSettings(settings.clone())).await;
    let ops = rig.ops();
    assert_eq!(
        about_the_output(&ops),
        [Op::OutputDevice(dac().id), Op::Exclusive(true)],
        "the device first: the default output would be reserved for a moment"
    );
    assert!(ops.contains(&Op::CurrentFilters(Filters::default())));
    assert!(rig.player.state.exclusive);
    assert_eq!(rig.player.state.normalization, None);

    settings.audio_device = None;
    rig.cmd(Cmd::SetPlaybackSettings(settings)).await;
    assert_eq!(
        about_the_output(&rig.ops()),
        [Op::Exclusive(false), Op::OutputDevice("auto".into())]
    );
    assert!(!rig.player.state.exclusive);
    assert_eq!(rig.player.state.normalization, Some(-6.0));
}

/// What was asked of the output, in order, among the other operations of a change of settings.
fn about_the_output(ops: &[Op]) -> Vec<Op> {
    ops.iter()
        .filter(|op| matches!(op, Op::OutputDevice(_) | Op::Exclusive(_)))
        .cloned()
        .collect()
}

/// Same when the chosen device goes away: shared on the default output, then exclusive again.
#[tokio::test]
async fn an_unplugged_device_gives_way_to_a_shared_default_output() {
    let mut rig = Rig::supporting(ExclusiveSupport::ChosenDevice, |s| {
        s.exclusive = true;
        s.audio_device = Some(dac());
        s.pause_on_unplug = false;
    })
    .play(&[1])
    .await;
    assert!(rig.player.state.exclusive);
    rig.event(Event::Devices(vec![speakers(), dac()])).await;
    assert_eq!(rig.ops(), []);

    rig.event(Event::Devices(vec![speakers()])).await;
    assert_eq!(
        rig.ops(),
        [Op::Exclusive(false), Op::OutputDevice("auto".into())]
    );
    assert!(!rig.player.state.exclusive);

    rig.event(Event::Devices(vec![speakers(), dac()])).await;
    assert_eq!(rig.ops(), [Op::OutputDevice(dac().id), Op::Exclusive(true)]);
    assert!(rig.player.state.exclusive);
}

/// macOS (#371): mpv plays on in silence when another app holds the device.
#[tokio::test]
async fn a_device_that_could_not_be_reserved_pauses_with_an_error() {
    let mut rig = Rig::supporting(ExclusiveSupport::ChosenDevice, |s| {
        s.exclusive = true;
        s.audio_device = Some(dac());
    });
    rig.pick(&[1], 0).await;
    rig.resolve().await;
    // Still about the previous file.
    rig.event(Event::ExclusiveRefused).await;
    assert_eq!(rig.toasts(), Vec::<String>::new());
    rig.opened().await;
    rig.at(50.0).await;
    rig.forget();

    rig.event(Event::ExclusiveRefused).await;
    assert_eq!(rig.ops(), [Op::Stop]);
    assert_eq!(rig.toasts(), ["error"]);
    assert!(rig.player.state.paused && rig.player.state.exclusive);
    // Said again by the output on its way out.
    rig.event(Event::ExclusiveRefused).await;
    assert_eq!(rig.toasts(), Vec::<String>::new());

    rig.cmd(Cmd::TogglePause).await;
    rig.resolve().await;
    assert_eq!(rig.ops(), [play(1, 50.0)]);
}

/// Turned off just before mpv says so: the shared output is fine.
#[tokio::test]
async fn a_late_refusal_does_not_stop_shared_playback() {
    let mut rig = Rig::supporting(ExclusiveSupport::ChosenDevice, |s| {
        s.audio_device = Some(dac());
    })
    .play(&[1])
    .await;
    rig.event(Event::ExclusiveRefused).await;
    assert_eq!(rig.ops(), []);
    assert_eq!(rig.toasts(), Vec::<String>::new());
    assert!(!rig.player.state.paused);
}

#[tokio::test]
async fn where_it_is_not_offered_the_setting_changes_nothing() {
    let rig = Rig::supporting(ExclusiveSupport::Unavailable, |s| {
        s.exclusive = true;
        s.audio_device = Some(dac());
    });
    assert!(!rig.player.state.exclusive);
}
