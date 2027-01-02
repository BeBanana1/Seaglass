//! Comfort options (#529): what depends on the person and the screen, for every theme at once. Plain data:
//! only the UI reads them.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Rows of the track lists (desktop). `Compact`: smaller cover, title and artists on one line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum TrackRows {
    #[default]
    Normal,
    Compact,
}

/// Size of the lyrics in "Now playing".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum LyricsSize {
    Small,
    #[default]
    Normal,
    Large,
}

/// Buttons of the player bar that can be hidden (desktop): all have another way in. The volume and the
/// queue always stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum BarButton {
    Suggestions,
    SleepTimer,
    MiniPlayer,
}

/// A set: a button sent twice is hidden once.
pub type HiddenBarButtons = BTreeSet<BarButton>;

#[cfg(test)]
mod tests {
    use super::super::UiSettings;
    use super::*;

    #[test]
    fn older_settings_change_nothing() {
        let s: UiSettings = serde_json::from_str(r#"{"theme":"studio"}"#).unwrap();
        assert_eq!(s.track_rows, TrackRows::Normal);
        assert_eq!(s.lyrics_size, LyricsSize::Normal);
        assert!(s.hidden_bar_buttons.is_empty());
    }

    #[test]
    fn choices_round_trip_without_duplicates() {
        let s: UiSettings = serde_json::from_str(
            r#"{"trackRows":"compact","lyricsSize":"large",
                "hiddenBarButtons":["miniPlayer","sleepTimer","miniPlayer"]}"#,
        )
        .unwrap();
        assert_eq!(s.track_rows, TrackRows::Compact);
        assert_eq!(s.lyrics_size, LyricsSize::Large);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(
            json["hiddenBarButtons"],
            serde_json::json!(["sleepTimer", "miniPlayer"])
        );
        assert_eq!(serde_json::from_value::<UiSettings>(json).unwrap(), s);
    }

    #[test]
    fn unknown_values_are_refused() {
        for bad in [
            r#"{"trackRows":"tiny"}"#,
            r#"{"lyricsSize":"huge"}"#,
            r#"{"hiddenBarButtons":["queue"]}"#,
        ] {
            assert!(serde_json::from_str::<UiSettings>(bad).is_err(), "{bad}");
        }
    }
}
