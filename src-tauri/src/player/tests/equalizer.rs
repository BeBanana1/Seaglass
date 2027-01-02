//! Gains that follow the equalizer sliders (#364), `equalizer.rs`.

use super::*;
use crate::player::eq::{EqProfile, EqSettings, Filter, FilterKind};

fn profile(gains: [f64; 2]) -> EqProfile {
    let band = |freq, gain| Filter {
        kind: FilterKind::Peaking,
        freq,
        gain,
        q: 1.41,
    };
    EqProfile {
        id: 1,
        name: "Bands".into(),
        preamp: None,
        filters: vec![band(100.0, gains[0]), band(1000.0, gains[1])],
    }
}

fn settings(gains: [f64; 2]) -> PlaybackSettings {
    PlaybackSettings {
        equalizer: EqSettings {
            enabled: true,
            active: Some(1),
            profiles: vec![profile(gains)],
        },
        ..PlaybackSettings::default()
    }
}

fn filters(gains: [f64; 2]) -> Filters {
    Filters {
        gain: None,
        eq: Some(Arc::new(profile(gains))),
    }
}

fn moved(gains: [f64; 2]) -> Cmd {
    Cmd::PreviewEqGains {
        profile: 1,
        gains: gains.to_vec(),
    }
}

/// Operations on the filters and the window: saving any setting also sends the cache size.
fn sent(rig: &Rig) -> Vec<Op> {
    let mut ops = rig.ops();
    ops.retain(|op| !matches!(op, Op::CacheSize(_)));
    ops
}

async fn preloaded() -> Rig {
    let mut rig = Rig::with(|s| *s = settings([0.0, 0.0]))
        .play(&[1, 2, 3])
        .await;
    rig.at(NEAR_END).await;
    rig.resolve_next().await;
    sent(&rig);
    rig
}

#[tokio::test]
async fn a_moving_slider_is_heard_and_leaves_the_preloaded_track() {
    let mut rig = preloaded().await;
    rig.cmd(moved([0.0, 3.0])).await;
    rig.cmd(moved([0.0, 3.0])).await;
    rig.cmd(moved([0.0, 6.0])).await;
    assert_eq!(
        sent(&rig),
        [
            Op::PreviewFilters(filters([0.0, 3.0])),
            Op::PreviewFilters(filters([0.0, 6.0])),
        ]
    );
    // Saved on release: the next track is loaded again with the new gains.
    rig.cmd(Cmd::SetPlaybackSettings(settings([0.0, 6.0])))
        .await;
    assert_eq!(
        sent(&rig),
        [Op::CurrentFilters(filters([0.0, 6.0])), Op::RemoveNext]
    );
}

#[tokio::test]
async fn a_slider_back_where_it_was_ends_like_any_other() {
    let mut rig = preloaded().await;
    rig.cmd(moved([0.0, 3.0])).await;
    rig.cmd(moved([0.0, 0.0])).await;
    sent(&rig);
    rig.cmd(Cmd::SetPlaybackSettings(settings([0.0, 0.0])))
        .await;
    assert_eq!(
        sent(&rig),
        [Op::CurrentFilters(filters([0.0, 0.0]))],
        "the preloaded track already has these gains"
    );
}

#[tokio::test]
async fn gains_that_cannot_be_saved_are_no_longer_heard() {
    let mut rig = preloaded().await;
    rig.cmd(moved([0.0, 3.0])).await;
    sent(&rig);
    rig.cmd(Cmd::EndEqPreview).await;
    assert_eq!(sent(&rig), [Op::CurrentFilters(filters([0.0, 0.0]))]);
    rig.cmd(Cmd::EndEqPreview).await;
    assert_eq!(sent(&rig), []);
}

#[tokio::test]
async fn a_track_that_starts_under_a_moving_slider_follows_it() {
    let mut rig = preloaded().await;
    rig.cmd(moved([0.0, 3.0])).await;
    sent(&rig);
    rig.event(Event::Advanced).await;
    assert_eq!(
        sent(&rig),
        [Op::DropPrevious, Op::PreviewFilters(filters([0.0, 3.0])),]
    );
}

#[tokio::test]
async fn nothing_is_sent_without_a_track_or_with_another_profile() {
    let mut rig = Rig::with(|s| *s = settings([0.0, 0.0]));
    rig.cmd(moved([0.0, 3.0])).await;
    assert_eq!(sent(&rig), []);

    let mut rig = preloaded().await;
    rig.cmd(Cmd::PreviewEqGains {
        profile: 2,
        gains: vec![1.0, 1.0],
    })
    .await;
    assert_eq!(sent(&rig), []);
}
