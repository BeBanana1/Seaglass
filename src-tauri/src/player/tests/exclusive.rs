//! Exclusive mode (`exclusive.rs`) and the output that does not open.

use super::*;
use crate::mpv::AudioDevice;
use crate::player::normalize::Normalization;
use crate::store::Store;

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

/// The device about to be opened keeps shared mode in its own profile: it is not reserved, not even
/// for a moment, nor the filters set twice. On Windows too.
#[tokio::test]
async fn a_device_whose_profile_is_shared_is_never_reserved() {
    for support in [ExclusiveSupport::ChosenDevice, ExclusiveSupport::AnyDevice] {
        let on = |device: Option<AudioDevice>, exclusive| PlaybackSettings {
            device_profiles: true,
            audio_device: device,
            exclusive,
            normalization: Normalization::Track,
            ..PlaybackSettings::default()
        };
        let mut rig = Rig::supporting(support, |s| *s = on(Some(speakers()), false))
            .play(&[1])
            .await;
        rig.event(Event::Devices(vec![speakers(), dac()])).await;
        // The DAC takes the settings of the speakers, then exclusive mode is turned on for it.
        rig.cmd(Cmd::SetPlaybackSettings(on(Some(dac()), false)))
            .await;
        rig.cmd(Cmd::SetPlaybackSettings(on(Some(dac()), true)))
            .await;
        let store = Arc::new(Store::in_memory().unwrap());
        rig.player.store = Some(Arc::clone(&store));
        rig.ops();

        // Settings › Playback sends what it knows: the settings of the DAC, on the speakers.
        let settings = on(Some(speakers()), true);
        settings.save(&store).unwrap();
        rig.cmd(Cmd::SetPlaybackSettings(settings)).await;
        let ops = rig.ops();
        assert_eq!(
            about_the_output(&ops),
            [Op::Exclusive(false), Op::OutputDevice(speakers().id)],
            "{support:?}"
        );
        assert_eq!(filters_set(&ops), 1, "{ops:?}");
        assert!(!rig.player.state.exclusive);
        assert_eq!(rig.player.state.normalization, Some(-6.0));
        rig.player.last_profile_save.take().unwrap().await.unwrap();
        assert!(!PlaybackSettings::try_load(&store).unwrap().exclusive);

        // Back to the DAC: opened, then reserved.
        rig.cmd(Cmd::SetPlaybackSettings(on(Some(dac()), false)))
            .await;
        let ops = rig.ops();
        assert_eq!(
            about_the_output(&ops),
            [Op::OutputDevice(dac().id), Op::Exclusive(true)]
        );
        assert_eq!(filters_set(&ops), 1, "{ops:?}");
        assert_eq!(rig.player.state.normalization, None);
        rig.player.last_profile_save.take().unwrap().await.unwrap();
        assert!(PlaybackSettings::try_load(&store).unwrap().exclusive);
    }
}

/// Same from the system's default output, where the setting waits (macOS).
#[tokio::test]
async fn leaving_the_default_output_does_not_reserve_a_shared_device() {
    let on = |device: Option<AudioDevice>, exclusive| PlaybackSettings {
        device_profiles: true,
        audio_device: device,
        exclusive,
        ..PlaybackSettings::default()
    };
    let mut rig = Rig::supporting(ExclusiveSupport::ChosenDevice, |s| {
        *s = on(Some(speakers()), false);
    })
    .play(&[1])
    .await;
    rig.event(Event::Devices(vec![speakers(), dac()])).await;
    for settings in [
        on(Some(dac()), false),
        on(Some(dac()), true),
        on(None, true),
    ] {
        rig.cmd(Cmd::SetPlaybackSettings(settings)).await;
    }
    assert!(!rig.player.state.exclusive);
    rig.ops();

    rig.cmd(Cmd::SetPlaybackSettings(on(Some(speakers()), true)))
        .await;
    assert_eq!(
        about_the_output(&rig.ops()),
        [Op::OutputDevice(speakers().id)]
    );
    // The DAC still has its own.
    rig.cmd(Cmd::SetPlaybackSettings(on(Some(dac()), false)))
        .await;
    assert_eq!(
        about_the_output(&rig.ops()),
        [Op::OutputDevice(dac().id), Op::Exclusive(true)]
    );
}

fn filters_set(ops: &[Op]) -> usize {
    ops.iter()
        .filter(|op| matches!(op, Op::CurrentFilters(_)))
        .count()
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

#[tokio::test]
async fn usb_dac_bit_perfect_follows_engine_events_and_suspends_normalization() {
    let mut settings = PlaybackSettings {
        exclusive: true,
        normalization: Normalization::Track,
        ..PlaybackSettings::default()
    };
    let mut rig = Rig::supporting(ExclusiveSupport::UsbDac, |s| *s = settings.clone())
        .play(&[1, 2])
        .await;
    // Not assumed active until the engine actually opens a USB DAC.
    assert!(!rig.player.state.exclusive);
    assert_eq!(rig.player.state.normalization, Some(-6.0));
    assert_eq!(rig.player.state.device_format, None);
    assert_eq!(rig.player.state.output_device, None);

    // Preload track 2 with normalization active.
    rig.at(NEAR_END).await;
    assert_eq!(rig.resolve_next().await, 2);
    assert!(rig.player.next.is_loaded());
    rig.ops();

    let format = crate::engine::AudioParams {
        format: "s24".into(),
        samplerate: 96_000,
        channel_count: 2,
    };
    rig.event(Event::UsbBitPerfect {
        active: true,
        device: Some("USB DAC".into()),
        format: Some(format.clone()),
    })
    .await;
    assert!(rig.player.state.exclusive);
    assert_eq!(rig.player.state.device_format, Some(format));
    assert_eq!(
        rig.player
            .state
            .output_device
            .as_ref()
            .and_then(|d| d.name.as_deref()),
        Some("USB DAC")
    );
    assert_eq!(rig.player.state.normalization, None);
    assert!(!rig.player.next.is_loaded());
    let ops = rig.ops();
    assert!(ops.contains(&Op::CurrentFilters(Filters::default())));
    assert!(ops.contains(&Op::RemoveNext));

    // Re-preloading track 2 must drop ReplayGain while bit-perfect is active.
    rig.at(NEAR_END).await;
    assert_eq!(rig.resolve_next().await, 2);
    let preload_ops = rig.ops();
    assert!(
        preload_ops.iter().any(|op| matches!(
            op,
            Op::Preload {
                filters: Filters { gain: None, .. },
                ..
            }
        )),
        "expected preload without gain, got {preload_ops:?}"
    );

    // Unplugged / moved back to speaker or Bluetooth: restores normalization and invalidates next.
    rig.event(Event::UsbBitPerfect {
        active: false,
        device: None,
        format: None,
    })
    .await;
    assert!(!rig.player.state.exclusive);
    assert_eq!(rig.player.state.device_format, None);
    assert_eq!(rig.player.state.output_device, None);
    assert_eq!(rig.player.state.normalization, Some(-6.0));
    assert!(!rig.player.next.is_loaded());
    assert!(rig.ops().contains(&Op::RemoveNext));

    // Re-engaging from Settings only forwards Op::Exclusive when the preference changes.
    settings.exclusive = false;
    rig.cmd(Cmd::SetPlaybackSettings(settings.clone())).await;
    assert!(rig.ops().contains(&Op::Exclusive(false)));

    settings.normalization = Normalization::Album;
    rig.cmd(Cmd::SetPlaybackSettings(settings.clone())).await;
    assert!(!rig.ops().contains(&Op::Exclusive(false)));

    settings.exclusive = true;
    rig.cmd(Cmd::SetPlaybackSettings(settings)).await;
    assert!(rig.ops().contains(&Op::Exclusive(true)));
}
