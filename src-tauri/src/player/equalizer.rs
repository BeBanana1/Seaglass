//! The equalizer in the actor (#546): the applied profile, the gains heard while a slider moves, and
//! the filters given to the engine. The profiles themselves are in `eq.rs`.

use std::sync::Arc;

use super::actor::Player;
use super::eq::{EqProfile, EqSettings};
use super::normalize::Normalization;
use crate::engine::{Engine, Filters, Op};

/// Equalizer held by the actor: setting and applied profile, shared with the engine.
#[derive(Debug, Clone, Default)]
pub(super) struct Equalizer {
    pub(super) settings: EqSettings,
    applied: Option<Arc<EqProfile>>,
    /// Applied profile with the gains being set on the sliders (#364): heard, not saved.
    preview: Option<Arc<EqProfile>>,
}

/// Profile actually applied by the engine (mpv, or `Equalizer.kt` on Android).
fn engine_profile(settings: &EqSettings) -> Option<EqProfile> {
    settings.applied().cloned()
}

impl Equalizer {
    pub(super) fn new(settings: EqSettings) -> Self {
        let applied = engine_profile(&settings).map(Arc::new);
        Self {
            settings,
            applied,
            preview: None,
        }
    }

    /// Name of the applied profile, for the signal path.
    pub(super) fn applied_name(&self) -> Option<String> {
        self.applied.as_ref().map(|p| p.name.clone())
    }

    pub(super) fn applied(&self) -> Option<Arc<EqProfile>> {
        self.applied.clone()
    }

    /// Profile heard on the current track: with the gains being set, if any.
    fn heard(&self) -> Option<Arc<EqProfile>> {
        self.preview.clone().or_else(|| self.applied.clone())
    }

    /// Gains set on the sliders of profile `id`; returns `true` if the sound changes. Only the
    /// applied profile is heard, and only while `gains` has one gain per filter: otherwise the
    /// profile was edited meanwhile.
    fn preview(&mut self, id: u32, gains: &[f64]) -> bool {
        let Some(applied) = self
            .applied
            .as_deref()
            .filter(|p| p.id == id && p.filters.len() == gains.len())
        else {
            return false;
        };
        let mut profile = applied.clone();
        for (filter, gain) in profile.filters.iter_mut().zip(gains) {
            filter.gain = *gain;
        }
        let changed = self.heard().as_deref() != Some(&profile);
        // Kept with the saved gains too: what the engine puts off during the gesture (offload on
        // Android) waits for its end.
        self.preview = Some(Arc::new(profile));
        changed
    }

    /// The gesture is over, back to the saved gains; returns `true` if there was one.
    fn end_preview(&mut self) -> bool {
        self.preview.take().is_some()
    }

    /// New setting; returns `true` if the applied profile changed.
    pub(super) fn set(&mut self, settings: EqSettings) -> bool {
        let applied = engine_profile(&settings);
        let changed = applied.as_ref() != self.applied.as_deref();
        self.settings = settings;
        if changed {
            self.applied = applied.map(Arc::new);
        }
        changed
    }
}

impl Player {
    /// Filters of the preloaded file: given normalization gain, saved equalizer.
    pub(super) fn filters(&self, gain: Option<f64>) -> Filters {
        Filters {
            gain,
            eq: self.equalizer.applied(),
        }
    }

    /// Filters of the current track: with the gains being set on the sliders (#364).
    pub(super) fn current_filters(&self, gain: Option<f64>) -> Filters {
        Filters {
            gain,
            eq: self.equalizer.heard(),
        }
    }

    /// Filters of the current track, set live (normalization or equalizer changed), then the
    /// preloaded track is removed so it is reloaded with its own.
    pub(super) async fn refresh_filters(&mut self) {
        self.refresh_current_filters().await;
        self.invalidate_next().await;
    }

    pub(super) async fn refresh_current_filters(&mut self) {
        let gain = self.normalizer.current_gain();
        if self.loaded {
            let filters = self.current_filters(gain);
            self.engine_op(Op::CurrentFilters(filters)).await;
            self.state.normalization = gain;
        }
    }

    /// Gains of a slider being moved (#364): on the current track only. The preloaded one keeps
    /// the saved gains, and is loaded again once the new ones are saved.
    pub(super) async fn preview_eq_gains(&mut self, profile: u32, gains: &[f64]) {
        if self.equalizer.preview(profile, gains) {
            self.send_preview().await;
        }
    }

    /// The track that starts was preloaded with the saved gains.
    pub(super) async fn preview_after_advance(&mut self) {
        if self.equalizer.preview.is_some() {
            self.send_preview().await;
        }
    }

    async fn send_preview(&mut self) {
        if !self.loaded {
            return;
        }
        let filters = self.current_filters(self.normalizer.current_gain());
        // No toast: there would be one per step of the slider.
        if let Ok(engine) = &self.engine
            && let Err(e) = engine.apply(Op::PreviewFilters(filters)).await
        {
            tracing::warn!("equalizer gains not heard: {e}");
        }
    }

    pub(super) async fn end_eq_preview(&mut self) {
        if self.equalizer.end_preview() {
            self.refresh_current_filters().await;
        }
    }

    /// Normalization, equalizer and exclusive mode, from Settings or from the profile of the
    /// output device: applied together (#455), so that the filters are set once, whatever changed,
    /// and the preloaded track, removed to be loaded again with its own, only once too.
    pub(super) async fn set_sound(
        &mut self,
        normalization: Normalization,
        equalizer: EqSettings,
        exclusive: bool,
    ) {
        let normalized = self.normalizer.effective();
        self.set_sound_after(normalized, normalization, equalizer, exclusive)
            .await;
    }

    /// Same, `normalized` being the normalization that the filters in place were set for.
    pub(super) async fn set_sound_after(
        &mut self,
        normalized: Normalization,
        normalization: Normalization,
        equalizer: EqSettings,
        exclusive: bool,
    ) {
        self.normalizer.mode = normalization;
        let previewed = self.equalizer.end_preview();
        let equalized = self.equalizer.set(equalizer);
        self.state.equalizer = self.equalizer.applied_name();
        // Before the filters: normalization is suspended in exclusive mode.
        self.set_exclusive(exclusive).await;
        self.note_device_profile();
        if equalized || self.normalizer.effective() != normalized {
            self.refresh_filters().await;
        } else if previewed {
            self.refresh_current_filters().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::eq::{Filter, FilterKind};
    use super::*;

    fn pk(freq: f64, gain: f64, q: f64) -> Filter {
        Filter {
            kind: FilterKind::Peaking,
            freq,
            gain,
            q,
        }
    }

    fn profile(id: u32, filters: Vec<Filter>) -> EqProfile {
        EqProfile {
            id,
            name: format!("P{id}"),
            preamp: None,
            filters,
        }
    }

    #[test]
    fn equalizer_reports_changes_of_the_applied_profile() {
        let a = profile(1, vec![pk(100.0, 2.0, 1.0)]);
        let off = EqSettings {
            enabled: false,
            active: Some(1),
            profiles: vec![a.clone()],
        };
        let mut eq = Equalizer::new(off.clone());
        assert!(eq.applied().is_none());
        let on = EqSettings {
            enabled: true,
            ..off.clone()
        };
        assert!(eq.set(on.clone()));
        assert_eq!(eq.applied().as_deref(), Some(&a));
        assert!(!eq.set(on.clone()), "rien de neuf");
        // Another, inactive profile added: the applied profile does not change.
        let mut more = on.clone();
        more.profiles.push(profile(2, vec![]));
        assert!(!eq.set(more.clone()));
        // The applied profile modified: change.
        more.profiles[0].filters[0].gain = 4.0;
        assert!(eq.set(more));
        assert!(eq.set(off));
        assert!(eq.applied().is_none());
    }

    #[test]
    fn a_preview_is_heard_without_touching_the_saved_profile() {
        let saved = profile(1, vec![pk(100.0, 2.0, 1.0), pk(1000.0, 0.0, 1.0)]);
        let settings = EqSettings {
            enabled: true,
            active: Some(1),
            profiles: vec![saved.clone(), profile(2, vec![pk(100.0, 1.0, 1.0)])],
        };
        let mut eq = Equalizer::new(settings.clone());
        assert!(eq.preview(1, &[2.0, 6.0]));
        assert!(!eq.preview(1, &[2.0, 6.0]), "already heard");
        let heard = eq.heard().unwrap();
        assert_eq!(heard.filters[1].gain, 6.0);
        assert_eq!(heard.effective_preamp(), -6.0, "the preamp follows");
        assert_eq!(eq.applied().as_deref(), Some(&saved));

        // Another profile, or filters added or removed meanwhile.
        assert!(!eq.preview(2, &[5.0]));
        assert!(!eq.preview(1, &[5.0]));
        assert_eq!(eq.heard(), Some(heard));

        assert!(eq.preview(1, &[2.0, 0.0]), "back to the saved gains");
        assert!(eq.end_preview(), "the gesture still has to end");
        assert!(!eq.end_preview());

        eq.set(EqSettings {
            enabled: false,
            ..settings
        });
        assert!(!eq.preview(1, &[2.0, 6.0]), "equalizer off");
    }
}
