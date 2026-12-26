//! A file's `af` chain: normalization gain (gitea#82) and equalizer preamp in a single `volume`
//! filter, then the equalizer's filters (gitea#428). Pure tested logic.
//!
//! The chain is always set **per file** (`af` option of `loadfile`, then
//! `file-local-options/af`): a file-local value replaces the whole `af` list, so a global
//! equalizer would be lost on every normalized track.

use serde_json::{Value, json};

use crate::engine::Filters;
use crate::player::eq::{EqProfile, FilterKind};

/// A libavfilter filter of the chain. Its gain can change while it runs (#364, `gain_commands`).
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    /// How `af-command` finds it.
    label: String,
    name: &'static str,
    /// Everything but the gain.
    shape: String,
    /// In dB, to the hundredth.
    gain: f64,
}

impl Stage {
    fn new(label: String, name: &'static str, shape: String, gain: f64) -> Self {
        let gain = (gain * 100.0).round() / 100.0;
        Self {
            label,
            name,
            shape,
            // No "-0.00".
            gain: if gain == 0.0 { 0.0 } else { gain },
        }
    }

    fn is_volume(&self) -> bool {
        self.name == VOLUME
    }

    fn value(&self) -> String {
        let Self {
            label,
            name,
            shape,
            gain,
        } = self;
        if self.is_volume() {
            format!("@{label}:{name}=volume={gain:.2}dB")
        } else {
            format!("@{label}:{name}={shape}:g={gain:.2}")
        }
    }

    /// The filter's name is the target: without one, mpv answers "error running command"
    /// although the gain changes.
    fn gain_command(&self) -> Value {
        let (option, gain) = if self.is_volume() {
            ("volume", format!("{:.2}dB", self.gain))
        } else {
            ("gain", format!("{:.2}", self.gain))
        };
        json!(["af-command", self.label, option, gain, self.name])
    }
}

const VOLUME: &str = "volume";

/// A file's chain: `volume`, then the equalizer's filters. libavfilter filters: `equalizer`
/// (peak), `bass` / `treble` (shelves), with the width given as Q (`t=q`), like AutoEQ's RBJ
/// biquads. With an equalizer, everything is there even at 0 dB: a filter that is missing
/// could not follow its slider without the chain being replaced, which clicks (#364). Computed
/// in 64 bits: ten bands at 0 dB then give back the very same samples, against an error of
/// -74 dBFS in 32 bits.
pub fn chain(filters: &Filters) -> Vec<Stage> {
    let eq = filters.eq.as_deref();
    let bands = eq.map(|p| p.filters.as_slice()).unwrap_or_default();
    let volume = filters.gain.unwrap_or(0.0) + eq.map_or(0.0, EqProfile::effective_preamp);
    let volume = Stage::new("vol".into(), VOLUME, String::new(), volume);
    let mut stages = Vec::new();
    if volume.gain != 0.0 || !bands.is_empty() {
        stages.push(volume);
    }
    stages.extend(bands.iter().enumerate().map(|(i, f)| {
        let name = match f.kind {
            FilterKind::Peaking => "equalizer",
            FilterKind::LowShelf => "bass",
            FilterKind::HighShelf => "treble",
        };
        let shape = format!("f={:.1}:t=q:w={:.3}:r=f64", f.freq, f.q);
        Stage::new(format!("eq{i}"), name, shape, f.gain)
    }));
    stages
}

/// Value of `af` (`@vol:volume=volume=-6.53dB,@eq0:equalizer=f=105.0:t=q:w=0.700:r=f64:g=3.40`),
/// empty without a filter.
pub fn af_value(chain: &[Stage]) -> String {
    let parts: Vec<String> = chain.iter().map(Stage::value).collect();
    parts.join(",")
}

/// Commands that take a running chain to the gains of another one, without a click; `None` if
/// the filters are not the same. The volume goes down before the bands go up and up after they
/// went down: nothing clips between two commands.
pub fn gain_commands(from: &[Stage], to: &[Stage]) -> Option<Vec<Value>> {
    let same =
        |(a, b): (&Stage, &Stage)| a.label == b.label && a.name == b.name && a.shape == b.shape;
    if from.len() != to.len() || !from.iter().zip(to).all(same) {
        return None;
    }
    let mut commands = Vec::new();
    let mut louder = None;
    for (a, b) in from.iter().zip(to).filter(|(a, b)| a.gain != b.gain) {
        if b.is_volume() && b.gain > a.gain {
            louder = Some(b.gain_command());
        } else {
            commands.push(b.gain_command());
        }
    }
    commands.extend(louder);
    Some(commands)
}

/// File options of `loadfile` (the `options` argument, comma-separated): start position
/// and `af` chain. `None` if there are none. A chain of several filters contains commas: it
/// is passed as `%length%value`, the unambiguous form of mpv's option lists.
pub fn file_options(start: f64, filters: &Filters) -> Option<String> {
    let mut options = Vec::new();
    if start.is_finite() && start > 0.0 {
        options.push(format!("start={start}"));
    }
    let af = af_value(&chain(filters));
    if !af.is_empty() {
        if af.contains(',') {
            options.push(format!("af=%{}%{af}", af.len()));
        } else {
            options.push(format!("af={af}"));
        }
    }
    (!options.is_empty()).then(|| options.join(","))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::player::eq::Filter;

    pub(crate) fn hd600() -> Arc<EqProfile> {
        Arc::new(EqProfile {
            id: 1,
            name: "HD 600".into(),
            preamp: Some(-6.2),
            filters: vec![
                Filter {
                    kind: FilterKind::LowShelf,
                    freq: 105.0,
                    gain: 5.5,
                    q: 0.7,
                },
                Filter {
                    kind: FilterKind::Peaking,
                    freq: 2386.0,
                    gain: -2.1,
                    q: 1.26,
                },
                Filter {
                    kind: FilterKind::HighShelf,
                    freq: 10_000.0,
                    gain: -1.4,
                    q: 0.7,
                },
            ],
        })
    }

    fn gain(g: Option<f64>) -> Filters {
        Filters { gain: g, eq: None }
    }

    fn af(filters: &Filters) -> String {
        af_value(&chain(filters))
    }

    /// Ten-band-like profile with an automatic preamp.
    fn bands(gains: &[f64]) -> Vec<Stage> {
        let filters = gains.iter().zip([100.0, 1000.0, 8000.0]);
        chain(&Filters {
            gain: None,
            eq: Some(Arc::new(EqProfile {
                id: 1,
                name: "Bands".into(),
                preamp: None,
                filters: filters
                    .map(|(&gain, freq)| Filter {
                        kind: FilterKind::Peaking,
                        freq,
                        gain,
                        q: 1.41,
                    })
                    .collect(),
            })),
        })
    }

    #[test]
    fn gain_only_is_unchanged() {
        assert_eq!(af(&gain(Some(-6.5))), "@vol:volume=volume=-6.50dB");
        assert_eq!(af(&gain(None)), "");
        assert_eq!(file_options(0.0, &gain(None)), None);
        assert_eq!(
            file_options(12.5, &gain(None)).as_deref(),
            Some("start=12.5")
        );
        assert_eq!(
            file_options(12.5, &gain(Some(3.1))).as_deref(),
            Some("start=12.5,af=@vol:volume=volume=3.10dB")
        );
        assert_eq!(
            file_options(0.0, &gain(Some(-1.0))).as_deref(),
            Some("af=@vol:volume=volume=-1.00dB")
        );
    }

    #[test]
    fn equalizer_chain_after_one_volume() {
        let chain = "@vol:volume=volume=-12.70dB,@eq0:bass=f=105.0:t=q:w=0.700:r=f64:g=5.50,\
                     @eq1:equalizer=f=2386.0:t=q:w=1.260:r=f64:g=-2.10,\
                     @eq2:treble=f=10000.0:t=q:w=0.700:r=f64:g=-1.40";
        let filters = Filters {
            gain: Some(-6.5),
            eq: Some(hd600()),
        };
        assert_eq!(af(&filters), chain, "gain and preamp merged");
        assert_eq!(
            file_options(42.0, &filters),
            Some(format!("start=42,af=%{}%{chain}", chain.len()))
        );
        // Without normalization (turned off, or exclusive mode): preamp alone.
        let eq_only = Filters {
            gain: None,
            eq: Some(hd600()),
        };
        assert!(af(&eq_only).starts_with("@vol:volume=volume=-6.20dB,@eq0:bass="));
    }

    #[test]
    fn a_flat_equalizer_is_still_in_the_chain() {
        let flat = af_value(&bands(&[0.0, 0.0]));
        assert_eq!(
            flat,
            "@vol:volume=volume=0.00dB,@eq0:equalizer=f=100.0:t=q:w=1.410:r=f64:g=0.00,\
             @eq1:equalizer=f=1000.0:t=q:w=1.410:r=f64:g=0.00"
        );
        assert_eq!(af_value(&bands(&[])), "", "no band, nothing to follow");
    }

    #[test]
    fn a_gain_changes_without_replacing_the_chain() {
        let command = |label: &str, option: &str, gain: &str, name: &str| {
            json!(["af-command", label, option, gain, name])
        };
        // A band goes up: the automatic preamp first.
        assert_eq!(
            gain_commands(&bands(&[0.0, 0.0]), &bands(&[0.0, 3.5])),
            Some(vec![
                command("vol", "volume", "-3.50dB", "volume"),
                command("eq1", "gain", "3.50", "equalizer"),
            ])
        );
        // Down again: the preamp last.
        assert_eq!(
            gain_commands(&bands(&[0.0, 3.5]), &bands(&[-2.0, 0.0])),
            Some(vec![
                command("eq0", "gain", "-2.00", "equalizer"),
                command("eq1", "gain", "0.00", "equalizer"),
                command("vol", "volume", "0.00dB", "volume"),
            ])
        );
        assert_eq!(gain_commands(&bands(&[1.0]), &bands(&[1.0])), Some(vec![]));
        // Another filter, or one more: the chain has to be replaced.
        assert_eq!(gain_commands(&bands(&[1.0]), &bands(&[1.0, 1.0])), None);
        assert_eq!(gain_commands(&bands(&[1.0]), &chain(&gain(None))), None);
        let mut wider = bands(&[1.0]);
        wider[1].shape = "f=100.0:t=q:w=0.700:r=f64".into();
        assert_eq!(gain_commands(&bands(&[1.0]), &wider), None);
    }
}
