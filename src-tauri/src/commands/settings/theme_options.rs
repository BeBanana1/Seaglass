//! Light or dark mode, and the settings each theme keeps for itself (#513). Plain data: the UI knows
//! which themes form a pair, and which one the system's mode gives.
//!
//! `UiSettings::theme_options` maps a family to its choices, shared by its light and dark variants (the
//! accent color is not: what can be read on black cannot always on white). A family not listed follows
//! the three settings of the same name in `UiSettings`, where "apply to all themes" writes, and
//! where a single choice was kept for every theme before.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{BarSignalPath, Theme};

pub type ThemeOptionsByFamily = BTreeMap<Theme, ThemeOptions>;

/// Mode chosen in Settings › Themes. `System` follows the device, live; a theme that only has one
/// variant keeps it in every mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

/// What the theme's drawing decides on desktop: the room in its player bar and its sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct ThemeOptions {
    /// `UiSettings::bar_signal_path` for this theme.
    pub bar_signal_path: BarSignalPath,
    /// `UiSettings::show_next_track` for this theme.
    pub show_next_track: bool,
    /// `UiSettings::sidebar_cover` for this theme.
    pub sidebar_cover: bool,
}

#[cfg(test)]
mod tests {
    use super::super::UiSettings;
    use super::*;
    use crate::store::Store;

    #[test]
    fn options_are_kept_per_theme_and_round_trip() {
        let s: UiSettings = serde_json::from_str(
            r#"{"themeMode":"system","themeOptions":{"studio":{"barSignalPath":"compact"},
                "atelier":{"showNextTrack":true,"sidebarCover":true}}}"#,
        )
        .unwrap();
        assert_eq!(s.theme_mode, Some(ThemeMode::System));
        assert_eq!(
            s.theme_options[&Theme::Studio],
            ThemeOptions {
                bar_signal_path: BarSignalPath::Compact,
                ..ThemeOptions::default()
            }
        );
        assert!(s.theme_options[&Theme::Atelier].show_next_track);
        assert!(!s.theme_options.contains_key(&Theme::Riso));
        let again: UiSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(again, s);
    }

    /// Settings of a version without them: no mode chosen, every theme on the single choices.
    #[test]
    fn older_settings_keep_their_choices_for_every_theme() {
        let s: UiSettings = serde_json::from_str(
            r#"{"theme":"studio","showNextTrack":true,"sidebarCover":true,"barSignalPath":"detailed"}"#,
        )
        .unwrap();
        assert_eq!(s.theme_mode, None);
        assert!(s.theme_options.is_empty());
        assert!(s.show_next_track && s.sidebar_cover);
        assert_eq!(s.bar_signal_path, BarSignalPath::Detailed);
    }

    #[test]
    fn unknown_values_are_refused() {
        for bad in [
            r#"{"themeMode":"dusk"}"#,
            r#"{"themeOptions":{"nope":{}}}"#,
            r#"{"themeOptions":{"studio":{"barSignalPath":"huge"}}}"#,
        ] {
            assert!(serde_json::from_str::<UiSettings>(bad).is_err(), "{bad}");
        }
    }

    /// Read back from the database, a theme of a later version only costs its own entry.
    #[test]
    fn an_unknown_theme_does_not_cost_the_others() {
        let store = Store::in_memory().unwrap();
        let saved = serde_json::json!({
            "themeMode": "dusk",
            "themeOptions": { "nope": {}, "studio": { "showNextTrack": true } },
        });
        store.set_setting(super::super::KEY_UI, &saved).unwrap();
        let s = super::super::load_from(Some(&store));
        assert_eq!(s.theme_mode, None);
        assert_eq!(s.theme_options.len(), 1);
        assert!(s.theme_options[&Theme::Studio].show_next_track);
    }
}
