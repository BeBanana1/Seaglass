//! Light or dark mode, and the settings each theme keeps for itself (#513, #527, #530, #571). Plain data: the UI
//! knows which themes form a pair, and which one the system's mode gives.
//!
//! `UiSettings::theme_options` maps a family to its choices, shared by its light and dark variants (the
//! accent color is not: what can be read on black cannot always on white). A family not listed follows
//! the settings of the same name in `UiSettings`, where "apply to all themes" writes, and where a single
//! choice was kept for every theme before.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{BarSignalPath, Theme, UiSettings};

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

/// Drawing of the play button, the progress bar and the volume (#527, #572). `Theme`: its own; the others are
/// the same in every theme, in its colors (`src/controls.css`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum ControlStyle {
    #[default]
    Theme,
    Thin,
    Thick,
    Segments,
    /// A round handle that always shows, where the others only have one on hover.
    Handle,
    /// A wavy played line and a thin straight rest line (#572).
    Wave,
    /// Mixing desk fader: tall rectangular handle over a thin line with tick marks (#572).
    Console,
    /// Row of round dots filled up to the position (#572).
    Dots,
}

/// Weight of the icons (#527). `Theme`: the one it was drawn with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum IconStyle {
    #[default]
    Theme,
    Light,
    Regular,
    Bold,
}

/// Behind "Now playing" (#530). `Theme`: its own; a theme without a drawing has nothing to take away,
/// and some already show the cover (`lib/nowPlayingBackground.ts`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum NowPlayingBackground {
    #[default]
    Theme,
    /// The cover of the current track, blurred.
    Cover,
    /// The background color of the theme alone.
    Plain,
}

/// Shape of the large cover in "Now playing" (#571). `Theme`: its own (frame, radius and
/// theme-specific effects included); the others replace it in every theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum CoverShape {
    #[default]
    Theme,
    Square,
    Round,
    Vinyl,
}

/// What the theme's drawing decides: the room in its player bar and its sidebar (desktop), its controls,
/// its icons, the background of "Now playing" and the shape of its cover (everywhere).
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
    /// `UiSettings::controls` for this theme.
    pub controls: ControlStyle,
    /// `UiSettings::icons` for this theme.
    pub icons: IconStyle,
    /// `UiSettings::now_playing_background` for this theme.
    pub now_playing_background: NowPlayingBackground,
    /// `UiSettings::cover_shape` for this theme.
    pub cover_shape: CoverShape,
}

impl UiSettings {
    /// The choices of the themes that are not in `theme_options`.
    fn common_options(&self) -> ThemeOptions {
        ThemeOptions {
            bar_signal_path: self.bar_signal_path,
            show_next_track: self.show_next_track,
            sidebar_cover: self.sidebar_cover,
            controls: self.controls,
            icons: self.icons,
            now_playing_background: self.now_playing_background,
            cover_shape: self.cover_shape,
        }
    }

    /// Gives the common player bar and sidebar to every theme. The controls, the icons, the background
    /// of "Now playing" and the shape of its cover a theme has of its own stay.
    pub(super) fn share_bar_options(&mut self) {
        let common = self.common_options();
        self.theme_options.retain(|_, own| {
            *own = ThemeOptions {
                controls: own.controls,
                icons: own.icons,
                now_playing_background: own.now_playing_background,
                cover_shape: own.cover_shape,
                ..common
            };
            *own != common
        });
    }
}

#[cfg(test)]
mod tests {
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

    /// Choices of a theme saved before #527, without the controls and the icons: the theme's own.
    #[test]
    fn controls_and_icons_are_the_themes_until_chosen() {
        let s: UiSettings = serde_json::from_str(
            r#"{"themeOptions":{"studio":{"showNextTrack":true},
                "riso":{"controls":"segments","icons":"light"}}}"#,
        )
        .unwrap();
        assert_eq!(
            (s.controls, s.icons),
            <(ControlStyle, IconStyle)>::default()
        );
        let studio = s.theme_options[&Theme::Studio];
        assert_eq!(studio.controls, ControlStyle::Theme);
        assert_eq!(studio.icons, IconStyle::Theme);
        let riso = s.theme_options[&Theme::Riso];
        assert_eq!(riso.controls, ControlStyle::Segments);
        assert_eq!(riso.icons, IconStyle::Light);
    }

    #[test]
    fn the_background_of_now_playing_is_the_themes_until_chosen() {
        let s: UiSettings = serde_json::from_str(
            r#"{"themeOptions":{"studio":{"icons":"bold"},
                "riso":{"nowPlayingBackground":"cover"}}}"#,
        )
        .unwrap();
        assert_eq!(s.now_playing_background, NowPlayingBackground::Theme);
        let background = |theme| s.theme_options[&theme].now_playing_background;
        assert_eq!(background(Theme::Studio), NowPlayingBackground::Theme);
        assert_eq!(background(Theme::Riso), NowPlayingBackground::Cover);
    }

    #[test]
    fn the_cover_shape_and_new_control_styles_round_trip() {
        for (name, expected) in [
            ("theme", CoverShape::Theme),
            ("square", CoverShape::Square),
            ("round", CoverShape::Round),
            ("vinyl", CoverShape::Vinyl),
        ] {
            let s: UiSettings = serde_json::from_str(&format!(
                r#"{{"coverShape":"{name}","themeOptions":{{"studio":{{"coverShape":"{name}"}}}}}}"#
            ))
            .unwrap();
            assert_eq!(s.cover_shape, expected);
            assert_eq!(s.theme_options[&Theme::Studio].cover_shape, expected);
            let again: UiSettings =
                serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(again, s);
        }
        for (name, expected) in [
            ("wave", ControlStyle::Wave),
            ("console", ControlStyle::Console),
            ("dots", ControlStyle::Dots),
        ] {
            let s: UiSettings = serde_json::from_str(&format!(
                r#"{{"controls":"{name}","themeOptions":{{"riso":{{"controls":"{name}"}}}}}}"#
            ))
            .unwrap();
            assert_eq!(s.controls, expected);
            assert_eq!(s.theme_options[&Theme::Riso].controls, expected);
            let again: UiSettings =
                serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(again, s);
        }
    }

    #[test]
    fn sharing_the_bar_keeps_the_controls_of_each_theme() {
        let mut s: UiSettings = serde_json::from_str(
            r#"{"showNextTrack":true,"icons":"bold","themeOptions":{
                "studio":{"sidebarCover":true,"icons":"bold"},
                "riso":{"barSignalPath":"compact","controls":"thin","icons":"bold"},
                "noir":{"sidebarCover":true,"icons":"bold","nowPlayingBackground":"plain"},
                "hotel":{"sidebarCover":true,"icons":"bold","coverShape":"vinyl"},
                "aero":{}}}"#,
        )
        .unwrap();
        s.share_bar_options();
        // Studio only had its bar apart: it follows the common choices again.
        assert!(!s.theme_options.contains_key(&Theme::Studio));
        let common = s.common_options();
        assert_eq!(
            s.theme_options[&Theme::Riso],
            ThemeOptions {
                controls: ControlStyle::Thin,
                ..common
            }
        );
        assert_eq!(
            s.theme_options[&Theme::Noir],
            ThemeOptions {
                now_playing_background: NowPlayingBackground::Plain,
                ..common
            }
        );
        assert_eq!(
            s.theme_options[&Theme::Hotel],
            ThemeOptions {
                cover_shape: CoverShape::Vinyl,
                ..common
            }
        );
        // Aero had the icons of the theme, where the common ones are bold.
        assert_eq!(
            s.theme_options[&Theme::Aero],
            ThemeOptions {
                icons: IconStyle::Theme,
                ..common
            }
        );
    }

    #[test]
    fn unknown_values_are_refused() {
        for bad in [
            r#"{"themeMode":"dusk"}"#,
            r#"{"themeOptions":{"nope":{}}}"#,
            r#"{"themeOptions":{"studio":{"barSignalPath":"huge"}}}"#,
            r#"{"themeOptions":{"studio":{"controls":"huge"}}}"#,
            r#"{"icons":"fill"}"#,
            r#"{"nowPlayingBackground":"video"}"#,
            r#"{"coverShape":"hex"}"#,
            r#"{"themeOptions":{"studio":{"coverShape":"hex"}}}"#,
        ] {
            assert!(serde_json::from_str::<UiSettings>(bad).is_err(), "{bad}");
        }
    }

    /// Going back to an older version that does not know a new control style or `coverShape`:
    /// only the unknown field falls back to its default, and every other choice of the theme stays.
    #[test]
    fn an_unknown_control_style_keeps_the_other_choices_of_the_theme() {
        let store = Store::in_memory().unwrap();
        let saved = serde_json::json!({
            "themeOptions": {
                "studio": {
                    "barSignalPath": "compact",
                    "showNextTrack": true,
                    "controls": "future-style",
                    "icons": "bold",
                    "nowPlayingBackground": "plain",
                    "coverShape": "vinyl",
                    "fromLaterVersion": "ignored",
                },
                "riso": {
                    "sidebarCover": true,
                    "controls": "segments",
                },
            },
        });
        store.set_setting(super::super::KEY_UI, &saved).unwrap();
        let s = super::super::load_from(Some(&store));
        assert_eq!(
            s.theme_options[&Theme::Studio],
            ThemeOptions {
                bar_signal_path: BarSignalPath::Compact,
                show_next_track: true,
                sidebar_cover: false,
                controls: ControlStyle::Theme,
                icons: IconStyle::Bold,
                now_playing_background: NowPlayingBackground::Plain,
                cover_shape: CoverShape::Vinyl,
            }
        );
        assert_eq!(
            s.theme_options[&Theme::Riso],
            ThemeOptions {
                sidebar_cover: true,
                controls: ControlStyle::Segments,
                ..ThemeOptions::default()
            }
        );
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
