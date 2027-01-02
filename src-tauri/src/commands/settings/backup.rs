//! Backup of the settings as a JSON text (gitea#352), copied and pasted through the clipboard:
//! interface and playback preferences only. No token, no session, no queue, no
//! history. The output device and exclusive mode, specific to the machine, are not
//! exported.
//!
//! The import takes the keys one by one onto the current settings: each goes through the
//! deserialization that already validates the settings commands (theme, zoom, accents...), then
//! through the same checks (pins, sorts, home). A key that is invalid, unknown or specific
//! to the other platform is ignored and named in the summary.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, State};

use super::super::{AppState, CmdResult, err};
use super::home_layout::{HomeLayout, MAX_KEPT, MAX_KEY_LEN};
use super::{UiSettings, pins, sorts};
use crate::i18n::tr;
use crate::player::{Cmd, PlaybackSettings};
use crate::store::StoreError;

const FORMAT: &str = "seaglass-settings";
const VERSION: u32 = 1;
/// Maximum size of the pasted text: a real export is a few kilobytes.
const MAX_LEN: usize = 256 * 1024;

/// Playback keys tied to the machine: never exported nor imported.
const PLAYBACK_LOCAL: [&str; 2] = ["audioDevice", "exclusive"];
/// Desktop-only settings (Android: ignored on import).
const UI_DESKTOP: [&str; 12] = [
    "closeAction",
    "discord",
    "zoom",
    "globalShortcuts",
    "showNextTrack",
    "sidebarCover",
    "lyricsCaption",
    "barSignalPath",
    "nowPlayingPanel",
    "libraryTree",
    "trackRows",
    "hiddenBarButtons",
];
/// Android-only settings (desktop: ignored on import).
const UI_ANDROID: [&str; 1] = ["remoteVolumeKeys"];
const PLAYBACK_DESKTOP: &[&str] = &[
    "cacheSize",
    "pauseOnUnplug",
    "resumeOnLaunch",
    "deviceProfiles",
];
/// Android-only settings (desktop: ignored on import).
const PLAYBACK_ANDROID: &[&str] = &["wifiQuality", "cellularQuality", "lowBatteryQuality"];

#[derive(Debug, Serialize, Deserialize)]
struct Backup {
    format: String,
    version: u32,
    #[serde(default)]
    ui: Option<Value>,
    #[serde(default)]
    playback: Option<Value>,
}

/// Keys taken and ignored, per section (`ui.theme`, `playback.autoRadio`...).
#[derive(Debug, Default, PartialEq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct ImportReport {
    pub applied: Vec<String>,
    pub ignored: Vec<String>,
}

fn export(ui: &UiSettings, playback: &PlaybackSettings) -> serde_json::Result<String> {
    let mut playback = serde_json::to_value(playback)?;
    if let Some(map) = playback.as_object_mut() {
        for key in PLAYBACK_LOCAL {
            map.remove(key);
        }
    }
    serde_json::to_string_pretty(&Backup {
        format: FORMAT.into(),
        version: VERSION,
        ui: Some(serde_json::to_value(ui)?),
        playback: Some(playback),
    })
}

fn invalid() -> String {
    tr(
        "ce texte n'est pas une sauvegarde de réglages de Seaglass",
        "this text is not a Seaglass settings backup",
    )
    .into()
}

/// Takes the keys of `text` onto the current settings. Pure logic: `desktop` chooses
/// the keys specific to a platform.
fn import(
    text: &str,
    ui: &UiSettings,
    playback: &PlaybackSettings,
    desktop: bool,
) -> CmdResult<(UiSettings, PlaybackSettings, ImportReport)> {
    if text.len() > MAX_LEN {
        return Err(invalid());
    }
    let backup: Backup = serde_json::from_str(text.trim()).map_err(|_| invalid())?;
    if backup.format != FORMAT {
        return Err(invalid());
    }
    if backup.version == 0 {
        return Err(invalid());
    }
    if backup.version > VERSION {
        return Err(tr(
            "sauvegarde faite par une version plus récente de Seaglass : mettez l'app à jour",
            "backup made by a newer version of Seaglass: update the app",
        )
        .into());
    }
    let mut report = ImportReport::default();

    let ui_skip: &[&str] = if desktop { &UI_ANDROID } else { &UI_DESKTOP };
    let mut ui = merge(ui, backup.ui.as_ref(), ui_skip, "ui", &mut report, ui_valid)?;
    forget_later_choices(&mut ui, backup.ui.as_ref(), &report);
    ui.pins = pins::normalize(ui.pins).map_err(err)?;
    ui.sorts = sorts::normalize(ui.sorts);
    ui.library_tree = ui.library_tree.normalize();

    let mut playback_skip: Vec<&str> = PLAYBACK_LOCAL.to_vec();
    playback_skip.extend_from_slice(if desktop {
        PLAYBACK_ANDROID
    } else {
        PLAYBACK_DESKTOP
    });
    let playback = merge(
        playback,
        backup.playback.as_ref(),
        &playback_skip,
        "playback",
        &mut report,
        |_, _| true,
    )?;
    Ok((ui, playback, report))
}

/// A backup made before the mode and the choices per theme (#513): its theme shows in the variant it names,
/// and its player bar goes to every theme, instead of staying hidden under what was chosen since. It knows
/// nothing of the controls, the icons (#527), the background of "Now playing" (#530) and the shape of its
/// cover (#571), which each theme keeps.
fn forget_later_choices(ui: &mut UiSettings, incoming: Option<&Value>, report: &ImportReport) {
    let applied = |key: &str| report.applied.iter().any(|k| k == &format!("ui.{key}"));
    let absent = |key: &str| incoming.is_some_and(|v| v.get(key).is_none());
    if applied("theme") && absent("themeMode") {
        ui.theme_mode = None;
    }
    let common = ["barSignalPath", "showNextTrack", "sidebarCover"];
    if common.iter().any(|key| applied(key)) && absent("themeOptions") {
        ui.share_bar_options();
    }
}

/// Checks of the settings commands that the deserialization does not do.
fn ui_valid(ui: &UiSettings, key: &str) -> bool {
    match key {
        "pins" => pins::normalize(ui.pins.clone()).is_ok(),
        "sorts" => sorts::are_valid(&ui.sorts),
        "home" => home_valid(&ui.home),
        _ => true,
    }
}

/// `HomeLayout::update` keeps the sections absent from the day's feed, up to `MAX_KEPT`.
pub(super) fn home_valid(home: &HomeLayout) -> bool {
    let key_ok = |k: &String| !k.is_empty() && k.chars().count() <= MAX_KEY_LEN;
    home.order.len() <= MAX_KEPT
        && home.hidden.len() <= MAX_KEPT
        && home.order.iter().all(key_ok)
        && home.hidden.iter().all(key_ok)
}

/// Sets the keys of `incoming` one by one onto `current`; a key that `T` refuses (or that
/// `check` refuses) is ignored, the others stay.
fn merge<T: Serialize + DeserializeOwned>(
    current: &T,
    incoming: Option<&Value>,
    skip: &[&str],
    section: &str,
    report: &mut ImportReport,
    check: impl Fn(&T, &str) -> bool,
) -> CmdResult<T> {
    let Value::Object(mut base) = serde_json::to_value(current).map_err(err)? else {
        return Err(invalid());
    };
    if let Some(incoming) = incoming {
        let Value::Object(incoming) = incoming else {
            return Err(invalid());
        };
        for (key, value) in incoming {
            let name = format!("{section}.{key}");
            if skip.contains(&key.as_str()) || !base.contains_key(key) {
                report.ignored.push(name);
                continue;
            }
            let mut trial: Map<String, Value> = base.clone();
            trial.insert(key.clone(), value.clone());
            match serde_json::from_value::<T>(Value::Object(trial.clone())) {
                Ok(t) if check(&t, key) => {
                    base = trial;
                    report.applied.push(name);
                }
                _ => report.ignored.push(name),
            }
        }
    }
    serde_json::from_value(Value::Object(base)).map_err(err)
}

/// Settings of this device, as JSON to paste elsewhere. A database that cannot be read is an
/// error: the defaults would pass for a backup.
#[tauri::command]
pub async fn export_settings(state: State<'_, AppState>) -> CmdResult<String> {
    let Some(store) = state.store.clone() else {
        return Err(tr(
            "base SQLite indisponible, réglages non copiés",
            "SQLite database unavailable, settings not copied",
        )
        .into());
    };
    let (ui, playback) = tokio::task::spawn_blocking(move || {
        Ok::<_, StoreError>((
            super::try_load(&store)?,
            PlaybackSettings::try_load(&store)?,
        ))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    export(&ui, &playback).map_err(err)
}

/// Imports a pasted backup, saves it and applies it; the UI then reloads.
#[tauri::command]
pub async fn import_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> CmdResult<ImportReport> {
    let Some(store) = state.store.clone() else {
        return Err(tr(
            "base SQLite indisponible, réglage non enregistré",
            "SQLite database unavailable, setting not saved",
        )
        .into());
    };
    let _ui_guard = super::UI_SETTINGS_LOCK.lock().await;
    let _pb_guard = crate::player::settings::PLAYBACK_SETTINGS_LOCK.lock().await;
    let store_for_load = store.clone();
    let current = tokio::task::spawn_blocking(move || PlaybackSettings::try_load(&store_for_load))
        .await
        .map_err(err)?
        .map_err(err)?;
    let before = super::read_to_change(&state).await?;
    let (ui, playback, report) = import(&text, &before, &current, cfg!(desktop))?;
    super::store_and_apply(&app, &state, &ui).await?;
    super::super::shortcuts::sync(&ui.pins);
    // Pins and language may have changed, as with `set_ui_settings` (#269).
    crate::integrations::notify_car_library_changed("root");
    if playback != current {
        let to_save = playback.clone();
        tokio::task::spawn_blocking(move || to_save.save(&store))
            .await
            .map_err(err)?
            .map_err(err)?;
        state
            .player
            .send(Cmd::SetPlaybackSettings(playback))
            .await
            .map_err(|_| tr("lecteur arrêté", "player stopped").to_owned())?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::super::Theme;
    use super::super::theme_options::{ControlStyle, ThemeMode, ThemeOptions};
    use super::*;

    const UUID: &str = "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5b";

    fn backup(ui: Value, playback: Value) -> String {
        serde_json::json!({ "format": FORMAT, "version": 1, "ui": ui, "playback": playback })
            .to_string()
    }

    #[test]
    fn an_older_backup_shows_as_it_was() {
        let ui = UiSettings {
            theme: Theme::StudioLight,
            theme_mode: Some(ThemeMode::Light),
            theme_options: [(Theme::Studio, ThemeOptions::default())].into(),
            ..UiSettings::default()
        };
        let playback = PlaybackSettings::default();
        let read = |incoming: Value, desktop: bool| {
            let text = backup(incoming, serde_json::json!({}));
            import(&text, &ui, &playback, desktop).unwrap().0
        };
        let older = serde_json::json!({ "theme": "studio", "showNextTrack": true });
        let after = read(older.clone(), true);
        assert_eq!((after.theme, after.theme_mode), (Theme::Studio, None));
        assert!(after.show_next_track && after.theme_options.is_empty());
        // What it does not know stays.
        let mut thin = ui.clone();
        let studio = thin.theme_options.get_mut(&Theme::Studio).unwrap();
        (studio.controls, studio.sidebar_cover) = (ControlStyle::Thin, true);
        let text = backup(older.clone(), serde_json::json!({}));
        let after = import(&text, &thin, &playback, true).unwrap().0;
        let studio = after.theme_options[&Theme::Studio];
        assert_eq!(studio.controls, ControlStyle::Thin);
        assert!(studio.show_next_track && !studio.sidebar_cover);
        // A phone ignores the player bar of the backup, and keeps its own choices.
        assert_eq!(read(older, false).theme_options, ui.theme_options);
        // Neither the theme nor the bar in it: nothing to forget.
        let other = read(serde_json::json!({ "zoom": 125 }), true);
        assert_eq!(other.theme_mode, ui.theme_mode);
        assert_eq!(other.theme_options, ui.theme_options);
        // A backup of this version carries its own.
        let own = read(
            serde_json::json!({
                "theme": "studio", "themeMode": "system", "sidebarCover": true,
                "themeOptions": { "riso": { "sidebarCover": true } },
            }),
            true,
        );
        assert_eq!(own.theme_mode, Some(ThemeMode::System));
        assert!(own.theme_options[&Theme::Riso].sidebar_cover && own.theme_options.len() == 1);
        // On a phone too: the controls and the icons are there as well (#527).
        let phone = read(
            serde_json::json!({ "themeOptions": { "riso": { "controls": "thick" } } }),
            false,
        );
        let riso = phone.theme_options[&Theme::Riso];
        assert_eq!(riso.controls, ControlStyle::Thick);
    }

    #[test]
    fn export_leaves_out_machine_settings_and_round_trips() {
        let ui = UiSettings {
            theme: Theme::Studio,
            ..UiSettings::default()
        };
        let playback = PlaybackSettings {
            exclusive: true,
            auto_radio: true,
            ..PlaybackSettings::default()
        };
        let text = export(&ui, &playback).unwrap();
        assert!(!text.contains("exclusive") && !text.contains("audioDevice"));
        let (ui2, pb2, report) = import(
            &text,
            &UiSettings::default(),
            &PlaybackSettings::default(),
            true,
        )
        .unwrap();
        assert_eq!(ui2, ui);
        assert!(pb2.auto_radio && !pb2.exclusive);
        assert!(report.applied.contains(&"ui.theme".into()));
        assert!(report.ignored.contains(&"playback.wifiQuality".into()));
    }

    #[test]
    fn invalid_keys_are_ignored_one_by_one() {
        let text = backup(
            serde_json::json!({
                "theme": "neon",
                "motion": "reduced",
                "zoom": 125,
                "unknown": 1,
                "pins": [{ "kind": "playlist", "uuid": "nope", "title": "x" }],
                "sorts": [{ "list": UUID, "key": "title", "descending": true }],
            }),
            serde_json::json!({ "autoRadio": true, "audioDevice": "wasapi/x", "cacheSize": 999 }),
        );
        let ui = UiSettings::default();
        let (ui2, pb, report) = import(&text, &ui, &PlaybackSettings::default(), false).unwrap();
        assert_eq!(ui2.theme, Theme::Seaglass);
        assert_eq!(ui2.motion, super::super::Motion::Reduced);
        assert_eq!(ui2.zoom, ui.zoom, "zoom: desktop only");
        assert!(ui2.pins.is_empty());
        assert_eq!(ui2.sorts.len(), 1);
        assert!(pb.auto_radio && pb.audio_device.is_none());
        for key in [
            "ui.theme",
            "ui.zoom",
            "ui.unknown",
            "ui.pins",
            "playback.audioDevice",
            "playback.cacheSize",
        ] {
            assert!(report.ignored.contains(&key.into()), "{key}");
        }
    }

    #[test]
    fn rejects_other_text_and_newer_versions() {
        let d = (UiSettings::default(), PlaybackSettings::default());
        assert!(import("hello", &d.0, &d.1, true).is_err());
        assert!(import(r#"{"format":"other","version":1}"#, &d.0, &d.1, true).is_err());
        let newer = r#"{"format":"seaglass-settings","version":2}"#;
        assert!(import(newer, &d.0, &d.1, true).is_err());
        assert!(import(&"x".repeat(MAX_LEN + 1), &d.0, &d.1, true).is_err());
    }

    #[test]
    fn android_ui_keys_are_ignored_on_desktop_only() {
        let text = backup(
            serde_json::json!({ "remoteVolumeKeys": true }),
            serde_json::json!({}),
        );
        let d = (UiSettings::default(), PlaybackSettings::default());
        let (desktop_ui, _, desktop_report) = import(&text, &d.0, &d.1, true).unwrap();
        assert!(!desktop_ui.remote_volume_keys);
        assert!(
            desktop_report
                .ignored
                .contains(&"ui.remoteVolumeKeys".into())
        );

        let (android_ui, _, android_report) = import(&text, &d.0, &d.1, false).unwrap();
        assert!(android_ui.remote_volume_keys);
        assert!(
            android_report
                .applied
                .contains(&"ui.remoteVolumeKeys".into())
        );
    }

    /// #470: off in settings saved before it, and only imported where there is a sidebar.
    #[test]
    fn the_sidebar_cover_is_off_by_default_and_desktop_only() {
        let d = (UiSettings::default(), PlaybackSettings::default());
        assert!(!d.0.sidebar_cover);
        let text = backup(
            serde_json::json!({ "sidebarCover": true }),
            serde_json::json!({}),
        );
        let (desktop_ui, _, report) = import(&text, &d.0, &d.1, true).unwrap();
        assert!(desktop_ui.sidebar_cover);
        assert!(report.applied.contains(&"ui.sidebarCover".into()));

        let (android_ui, _, report) = import(&text, &d.0, &d.1, false).unwrap();
        assert!(!android_ui.sidebar_cover);
        assert!(report.ignored.contains(&"ui.sidebarCover".into()));
    }

    /// #474: off in settings saved before it, and only imported where there is a player bar.
    #[test]
    fn the_lyrics_caption_is_off_by_default_and_desktop_only() {
        let d = (UiSettings::default(), PlaybackSettings::default());
        assert!(!d.0.lyrics_caption);
        let text = backup(
            serde_json::json!({ "lyricsCaption": true }),
            serde_json::json!({}),
        );
        let (desktop_ui, _, report) = import(&text, &d.0, &d.1, true).unwrap();
        assert!(desktop_ui.lyrics_caption);
        assert!(report.applied.contains(&"ui.lyricsCaption".into()));

        let (android_ui, _, report) = import(&text, &d.0, &d.1, false).unwrap();
        assert!(!android_ui.lyrics_caption);
        assert!(report.ignored.contains(&"ui.lyricsCaption".into()));
    }

    /// #529: the size of the lyrics goes everywhere, the rows and the buttons of the bar only to a
    /// desktop.
    #[test]
    fn a_phone_only_takes_the_size_of_the_lyrics_from_the_comfort_options() {
        use super::super::comfort::{BarButton, LyricsSize, TrackRows};
        let d = (UiSettings::default(), PlaybackSettings::default());
        let text = backup(
            serde_json::json!({
                "trackRows": "compact",
                "lyricsSize": "large",
                "hiddenBarButtons": ["sleepTimer"],
            }),
            serde_json::json!({}),
        );
        let (desktop_ui, _, report) = import(&text, &d.0, &d.1, true).unwrap();
        assert_eq!(desktop_ui.track_rows, TrackRows::Compact);
        assert_eq!(desktop_ui.lyrics_size, LyricsSize::Large);
        assert!(
            desktop_ui
                .hidden_bar_buttons
                .contains(&BarButton::SleepTimer)
        );
        assert!(report.ignored.is_empty());

        let (android_ui, _, report) = import(&text, &d.0, &d.1, false).unwrap();
        assert_eq!(android_ui.lyrics_size, LyricsSize::Large);
        assert_eq!(android_ui.track_rows, TrackRows::Normal);
        assert!(android_ui.hidden_bar_buttons.is_empty());
        assert_eq!(report.ignored.len(), 2);
    }

    /// #512: the theme's own in settings saved before it, and only imported where there is a player
    /// bar.
    #[test]
    fn the_signal_path_of_the_bar_follows_the_theme_by_default_and_is_desktop_only() {
        use super::super::BarSignalPath;
        let d = (UiSettings::default(), PlaybackSettings::default());
        assert_eq!(d.0.bar_signal_path, BarSignalPath::Theme);
        let set = |value: &str| {
            backup(
                serde_json::json!({ "barSignalPath": value }),
                serde_json::json!({}),
            )
        };
        let (desktop_ui, _, report) = import(&set("detailed"), &d.0, &d.1, true).unwrap();
        assert_eq!(desktop_ui.bar_signal_path, BarSignalPath::Detailed);
        assert!(report.applied.contains(&"ui.barSignalPath".into()));

        let (android_ui, _, report) = import(&set("detailed"), &d.0, &d.1, false).unwrap();
        assert_eq!(android_ui.bar_signal_path, BarSignalPath::Theme);
        assert!(report.ignored.contains(&"ui.barSignalPath".into()));

        let (unknown_ui, _, report) = import(&set("full"), &d.0, &d.1, true).unwrap();
        assert_eq!(unknown_ui.bar_signal_path, BarSignalPath::Theme);
        assert!(report.ignored.contains(&"ui.barSignalPath".into()));
    }

    /// #469: without the ids that are not folders', and only where there is a sidebar.
    #[test]
    fn the_library_tree_is_imported_on_desktop_only() {
        const FOLDER: &str = "ff035142-e782-4731-899a-c815500743c5";
        let d = (UiSettings::default(), PlaybackSettings::default());
        let text = backup(
            serde_json::json!({ "libraryTree": { "open": true, "folders": [FOLDER, "root"] } }),
            serde_json::json!({}),
        );
        let (desktop_ui, _, report) = import(&text, &d.0, &d.1, true).unwrap();
        assert!(desktop_ui.library_tree.open && !desktop_ui.library_tree.playlists);
        assert_eq!(desktop_ui.library_tree.folders, [FOLDER]);
        assert!(report.applied.contains(&"ui.libraryTree".into()));

        let (android_ui, _, report) = import(&text, &d.0, &d.1, false).unwrap();
        assert_eq!(android_ui.library_tree, d.0.library_tree);
        assert!(report.ignored.contains(&"ui.libraryTree".into()));
    }
}
