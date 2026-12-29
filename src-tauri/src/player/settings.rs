//! Playback settings, stored apart from the UI settings (`playback.settings` key of the
//! `kv` table): the player reads them before launching mpv.

use std::sync::Arc;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use super::eq::EqSettings;
use super::normalize::Normalization;
use crate::mpv::{AudioDevice, CacheSize};
use crate::store::Store;
use crate::tidal::models::AudioQuality;

const KEY: &str = "playback.settings";

/// Serializes the read-modify-save of the playback settings: the Settings page, the import and
/// the device profiles each write the whole record (#167, #269).
pub(crate) static PLAYBACK_SETTINGS_LOCK: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct PlaybackSettings {
    /// Size of mpv's cache, in MiB (gitea#16).
    pub cache_size: CacheSize,
    /// Track without a hi-res version: play the hi-res edition of the same recording if it
    /// exists (gitea#18), or offer it (gitea#59).
    pub hires_upgrade: HiresUpgrade,
    /// Volume normalization through ReplayGain (gitea#82), off by default.
    pub normalization: Normalization,
    /// Parametric equalizer (gitea#428, Android gitea#467), off by default.
    pub equalizer: EqSettings,
    /// Chosen output device (gitea#79); `None` = the system's default device. Kept even when
    /// unplugged: the player falls back to the default and returns to it when it is plugged
    /// back in.
    pub audio_device: Option<AudioDevice>,
    /// WASAPI exclusive mode (gitea#245), off by default: other apps get no sound during
    /// playback, and normalization is suspended. No effect on Android.
    pub exclusive: bool,
    /// End of queue: carry on with the last track's radio (gitea#78). Off by default.
    pub auto_radio: bool,
    /// Suggestions mixed into a list (#379): how often one plays (#394).
    pub suggestion_interval: SuggestionInterval,
    /// Desktop: pause when the output device in use disappears (headset unplugged, gitea#348). On
    /// by default.
    pub pause_on_unplug: bool,
    /// Desktop: resume playback when the app launches (gitea#353). Off by default.
    pub resume_on_launch: bool,
    /// Desktop: volume, normalization, exclusive mode and equalizer profile kept per output
    /// device (gitea#416, `player::profiles`). Off by default: global settings.
    pub device_profiles: bool,
    /// Android: quality requested from TIDAL on an unmetered network (Wi-Fi, gitea#365, gitea#366),
    /// Lossless by default. No effect on desktop, which is always Hi-Res Lossless.
    pub wifi_quality: MobileQuality,
    /// Android: quality on a metered network (mobile data, tethering, gitea#365).
    pub cellular_quality: MobileQuality,
    /// Android: cap the quality when the battery is low (gitea#365, `player::quality`). Off by
    /// default.
    pub low_battery_quality: bool,
}

/// A suggestion comes after this many tracks of the list: from one after each track to 50, beyond
/// which few lists would ever get one. Any other number is refused on deserialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/", type = "number")
)]
pub struct SuggestionInterval(u32);

impl SuggestionInterval {
    const MIN: u32 = 1;
    const MAX: u32 = 50;

    pub fn tracks(self) -> u32 {
        self.0
    }
}

impl Default for SuggestionInterval {
    fn default() -> Self {
        Self(3)
    }
}

impl TryFrom<u32> for SuggestionInterval {
    type Error = String;

    fn try_from(tracks: u32) -> Result<Self, Self::Error> {
        if (Self::MIN..=Self::MAX).contains(&tracks) {
            Ok(Self(tracks))
        } else {
            Err(format!(
                "suggestion interval out of bounds: {tracks} ({} to {})",
                Self::MIN,
                Self::MAX
            ))
        }
    }
}

impl From<SuggestionInterval> for u32 {
    fn from(interval: SuggestionInterval) -> Self {
        interval.tracks()
    }
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            cache_size: CacheSize::default(),
            hires_upgrade: HiresUpgrade::default(),
            normalization: Normalization::default(),
            equalizer: EqSettings::default(),
            audio_device: None,
            exclusive: false,
            auto_radio: false,
            suggestion_interval: SuggestionInterval::default(),
            pause_on_unplug: true,
            resume_on_launch: false,
            device_profiles: false,
            wifi_quality: MobileQuality::default(),
            cellular_quality: MobileQuality::default(),
            low_battery_quality: false,
        }
    }
}

/// Playback quality on Android (gitea#325, gitea#366), the tiers of the TIDAL API. Listening there
/// often goes through Bluetooth, which re-encodes the sound: "High" (AAC 320 kbit/s) needs
/// about three times less data than FLAC, "Low" (HE-AAC 96 kbit/s) ten times less.
/// Ascending order: `Ord` is used to cap (gitea#365).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum MobileQuality {
    Low,
    High,
    #[default]
    Lossless,
    /// FLAC up to 24 bits / 192 kHz, hi-res edition included as on desktop. Android brings
    /// 24 bits down to 16 bits (no float output), the sample rate stays.
    Max,
}

impl MobileQuality {
    pub fn audio_quality(self) -> AudioQuality {
        match self {
            Self::Low => AudioQuality::Low,
            Self::High => AudioQuality::High,
            Self::Lossless => AudioQuality::Lossless,
            Self::Max => AudioQuality::HiResLossless,
        }
    }
}

/// What to do with a hi-res edition found for a track that has none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum HiresUpgrade {
    /// Play it instead, without asking (shown in the signal path).
    #[default]
    Auto,
    /// Play the original track and offer the edition in the player bar.
    Ask,
    Off,
}

/// Also accepts the on/off switch of versions 0.4.8 to 0.4.14 (`true` = automatic).
impl<'de> Deserialize<'de> for HiresUpgrade {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Legacy(bool),
            Mode(String),
        }
        match Repr::deserialize(deserializer)? {
            Repr::Legacy(true) => Ok(Self::Auto),
            Repr::Legacy(false) => Ok(Self::Off),
            Repr::Mode(mode) => match mode.as_str() {
                "auto" => Ok(Self::Auto),
                "ask" => Ok(Self::Ask),
                "off" => Ok(Self::Off),
                _ => Err(D::Error::unknown_variant(&mode, &["auto", "ask", "off"])),
            },
        }
    }
}

impl PlaybackSettings {
    /// Saved settings; defaults without a database or if it cannot be read.
    pub fn load(store: Option<&Store>) -> Self {
        let Some(store) = store else {
            return Self::default();
        };
        Self::try_load(store).unwrap_or_else(|e| {
            tracing::warn!("playback settings not read, using defaults: {e}");
            Self::default()
        })
    }

    /// `load`, off the async workers: a read may wait on SQLite's lock (#350).
    pub async fn read(store: Option<Arc<Store>>) -> Self {
        tokio::task::spawn_blocking(move || Self::load(store.as_deref()))
            .await
            .unwrap_or_default()
    }

    /// Saved settings, before saving them again: a database that cannot be read is an error, not
    /// defaults to write over them. A field that cannot be read (old version, size removed from
    /// the choices) takes its default (`Store::load_fields`).
    pub fn try_load(store: &Store) -> crate::store::Result<Self> {
        store.load_fields(KEY, Self::migrate)
    }

    /// `mobileQuality` (a single quality, 0.5.22 to 0.5.29) becomes the quality of both networks
    /// (gitea#365).
    fn migrate(saved: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(old) = saved.remove("mobileQuality") {
            saved.entry("wifiQuality").or_insert_with(|| old.clone());
            saved.entry("cellularQuality").or_insert(old);
        }
    }

    pub fn save(&self, store: &Store) -> crate::store::Result<()> {
        store.set_setting(KEY, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_default_and_invalid_size_is_rejected() {
        let s: PlaybackSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.cache_size, CacheSize::Mib64);
        assert_eq!(
            s.hires_upgrade,
            HiresUpgrade::Auto,
            "automatic by default, including since a 0.4.7"
        );
        assert_eq!(s.normalization, Normalization::Off, "off by default");
        let s: PlaybackSettings = serde_json::from_str(r#"{"cacheSize":256}"#).unwrap();
        assert_eq!(s.cache_size, CacheSize::Mib256);
        assert!(serde_json::from_str::<PlaybackSettings>(r#"{"cacheSize":100}"#).is_err());
        assert_eq!(
            serde_json::to_string(&PlaybackSettings::default()).unwrap(),
            r#"{"cacheSize":64,"hiresUpgrade":"auto","normalization":"off","equalizer":{"enabled":false,"active":null,"profiles":[]},"audioDevice":null,"exclusive":false,"autoRadio":false,"suggestionInterval":3,"pauseOnUnplug":true,"resumeOnLaunch":false,"deviceProfiles":false,"wifiQuality":"lossless","cellularQuality":"lossless","lowBatteryQuality":false}"#
        );
        assert!(!s.auto_radio, "automatic radio off by default");
        assert!(!s.exclusive, "exclusive mode off by default");
        assert!(s.pause_on_unplug, "pause on unplug by default (gitea#348)");
        assert!(
            !s.resume_on_launch,
            "no resume at launch by default (gitea#353)"
        );
        assert!(!s.device_profiles, "global settings by default (gitea#416)");
    }

    #[test]
    fn suggestion_intervals_are_bounded() {
        for tracks in [1, 3, 7, 50] {
            let json = format!(r#"{{"suggestionInterval":{tracks}}}"#);
            let s: PlaybackSettings = serde_json::from_str(&json).unwrap();
            assert_eq!(s.suggestion_interval.tracks(), tracks);
        }
        for bad in ["0", "51", "-3", "2.5", "null", "\"3\""] {
            let json = format!(r#"{{"suggestionInterval":{bad}}}"#);
            assert!(
                serde_json::from_str::<PlaybackSettings>(&json).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn mobile_quality_is_lossless_unless_asked() {
        let read =
            |json: &str| serde_json::from_str::<PlaybackSettings>(json).map(|s| s.wifi_quality);
        assert_eq!(read("{}").unwrap(), MobileQuality::Lossless);
        assert_eq!(
            read(r#"{"wifiQuality":"high"}"#).unwrap(),
            MobileQuality::High
        );
        assert_eq!(
            read(r#"{"wifiQuality":"low"}"#).unwrap(),
            MobileQuality::Low
        );
        assert_eq!(
            read(r#"{"wifiQuality":"max"}"#).unwrap(),
            MobileQuality::Max
        );
        assert!(read(r#"{"wifiQuality":"hires"}"#).is_err());
        assert_eq!(MobileQuality::Low.audio_quality(), AudioQuality::Low);
        assert_eq!(MobileQuality::High.audio_quality(), AudioQuality::High);
        assert_eq!(
            MobileQuality::Lossless.audio_quality(),
            AudioQuality::Lossless
        );
        assert_eq!(
            MobileQuality::Max.audio_quality(),
            AudioQuality::HiResLossless
        );
        assert!(MobileQuality::Low < MobileQuality::High);
        assert!(MobileQuality::Lossless < MobileQuality::Max);
    }

    #[test]
    fn single_mobile_quality_becomes_both_networks() {
        let read = |json: &str| {
            let store = Store::in_memory().unwrap();
            let saved: serde_json::Value = serde_json::from_str(json).unwrap();
            store.set_setting(KEY, &saved).unwrap();
            let s = PlaybackSettings::try_load(&store).unwrap();
            (s.wifi_quality, s.cellular_quality, s.low_battery_quality)
        };
        assert_eq!(
            read(r#"{"mobileQuality":"high"}"#),
            (MobileQuality::High, MobileQuality::High, false)
        );
        assert_eq!(
            read(r#"{"wifiQuality":"max","cellularQuality":"low","lowBatteryQuality":true}"#),
            (MobileQuality::Max, MobileQuality::Low, true)
        );
        assert_eq!(
            read("{}"),
            (MobileQuality::Lossless, MobileQuality::Lossless, false)
        );
        assert_eq!(
            read(r#"{"mobileQuality":"x","lowBatteryQuality":true}"#),
            (MobileQuality::Lossless, MobileQuality::Lossless, true),
            "an unknown quality leaves the other settings"
        );
    }

    #[test]
    fn audio_device_is_validated() {
        let s: PlaybackSettings = serde_json::from_str(
            r#"{"audioDevice":{"id":"wasapi/{27264a86-c734-4c85-876c-dcfeb567529f}","name":"DAC"}}"#,
        )
        .unwrap();
        assert_eq!(s.audio_device.map(|d| d.name), Some("DAC".into()));
        assert!(
            serde_json::from_str::<PlaybackSettings>(
                r#"{"audioDevice":{"id":"openal","name":"x"}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn hires_upgrade_reads_the_old_switch() {
        let read =
            |json: &str| serde_json::from_str::<PlaybackSettings>(json).map(|s| s.hires_upgrade);
        assert_eq!(
            read(r#"{"hiresUpgrade":true}"#).unwrap(),
            HiresUpgrade::Auto
        );
        assert_eq!(
            read(r#"{"hiresUpgrade":false}"#).unwrap(),
            HiresUpgrade::Off
        );
        assert_eq!(
            read(r#"{"hiresUpgrade":"ask"}"#).unwrap(),
            HiresUpgrade::Ask
        );
        assert_eq!(
            read(r#"{"hiresUpgrade":"off"}"#).unwrap(),
            HiresUpgrade::Off
        );
        assert!(read(r#"{"hiresUpgrade":"always"}"#).is_err());
        assert!(read(r#"{"hiresUpgrade":1}"#).is_err());
    }

    #[test]
    fn an_unreadable_equalizer_profile_leaves_the_others() {
        let store = Store::in_memory().unwrap();
        let profile = |id: u32, kind: &str| {
            serde_json::json!({
                "id": id,
                "name": format!("P{id}"),
                "filters": [{ "kind": kind, "freq": 100.0, "gain": 2.0, "q": 1.0 }],
            })
        };
        let saved = serde_json::json!({
            "autoRadio": true,
            "equalizer": {
                "enabled": true,
                "active": 2,
                "profiles": [profile(1, "notch"), profile(2, "peaking")],
            },
        });
        store.set_setting(KEY, &saved).unwrap();
        let read = PlaybackSettings::try_load(&store).unwrap();
        assert!(read.auto_radio && read.equalizer.enabled);
        assert_eq!(read.equalizer.applied().unwrap().name, "P2");
        assert_eq!(read.equalizer.profiles.len(), 1);
    }
}
