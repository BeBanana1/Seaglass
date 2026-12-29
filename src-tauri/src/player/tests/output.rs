//! Output device (`output.rs`) and the settings kept for it (`profiles.rs`).

use super::*;
use crate::mpv::AudioDevice;
use crate::player::eq::{EqProfile, EqSettings, Filter, FilterKind};
use crate::player::normalize::Normalization;

fn device(name: &str) -> AudioDevice {
    AudioDevice {
        id: format!("wasapi/{{{name}}}"),
        name: name.into(),
    }
}

/// Unplugged while the track is still being resolved (#455): it would have started on the
/// speakers a moment later.
#[tokio::test]
async fn a_device_unplugged_before_the_track_starts_pauses_too() {
    let mut rig = Rig::with(|s| {
        s.audio_device = Some(device("dac"));
        s.pause_on_unplug = true;
    });
    rig.event(Event::Devices(vec![device("dac"), device("speakers")]))
        .await;
    rig.pick(&[1], 0).await;
    rig.forget();
    rig.event(Event::Devices(vec![device("speakers")])).await;
    assert!(rig.player.state.paused && !rig.player.state.loading);
    assert_eq!(rig.toasts(), ["info"], "one message, the pause");
    let ops = rig.ops();
    assert!(
        matches!(&ops[..], [Op::Interrupt { paused: true, .. }, Op::OutputDevice(id)] if id == "auto"),
        "silenced before the output changes: {ops:?}"
    );
}

/// Normalization and equalizer both change with the device (#455): the filters are set once.
#[tokio::test]
async fn a_change_of_device_sets_the_filters_once() {
    let equalizer = |enabled| EqSettings {
        enabled,
        active: Some(1),
        profiles: vec![EqProfile {
            id: 1,
            name: "Bass".into(),
            preamp: None,
            filters: vec![Filter {
                kind: FilterKind::Peaking,
                freq: 100.0,
                gain: 3.0,
                q: 1.0,
            }],
        }],
    };
    let on = |name, sound| PlaybackSettings {
        device_profiles: true,
        audio_device: Some(device(name)),
        normalization: if sound {
            Normalization::Track
        } else {
            Normalization::Off
        },
        equalizer: equalizer(sound),
        ..PlaybackSettings::default()
    };
    let mut rig = Rig::with(|s| *s = on("dac", true)).play(&[1, 2]).await;
    rig.event(Event::Devices(vec![device("dac"), device("speakers")]))
        .await;
    // The speakers take the settings in effect, then get their own.
    rig.cmd(Cmd::SetPlaybackSettings(on("speakers", true)))
        .await;
    rig.cmd(Cmd::SetPlaybackSettings(on("speakers", false)))
        .await;
    assert_eq!(rig.player.state.equalizer, None);
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    rig.ops();

    rig.cmd(Cmd::SetPlaybackSettings(on("dac", false))).await;
    let state = &rig.player.state;
    assert_eq!(state.equalizer.as_deref(), Some("Bass"));
    assert_eq!(state.normalization, Some(-6.0));
    let ops = rig.ops();
    let count = |wanted: fn(&Op) -> bool| ops.iter().filter(|op| wanted(op)).count();
    assert_eq!(
        count(|op| matches!(op, Op::CurrentFilters(_))),
        1,
        "{ops:?}"
    );
    assert_eq!(count(|op| matches!(op, Op::RemoveNext)), 1, "{ops:?}");

    // The speakers kept theirs, not a mix of the two.
    rig.cmd(Cmd::SetPlaybackSettings(on("speakers", true)))
        .await;
    assert_eq!(rig.player.state.equalizer, None);
    assert_eq!(rig.player.state.normalization, None);
}
