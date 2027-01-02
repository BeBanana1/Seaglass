//! What's new after an update (#515): the few highlights of each version, written by hand in both
//! languages, apart from the version log. `highlights.json` is embedded at build time;
//! `pnpm release:prepare` fills it from `changes/highlights/*.json` (`changes/README.md`).
//!
//! What was already seen is a version number kept under a key of its own: not an interface setting,
//! which a settings backup would take to another device. It goes up when the dialog is closed, so an
//! app closed before that shows it again.

use serde::{Deserialize, Serialize};
use tauri::State;

use super::changelog::{CURRENT as CURRENT_PLATFORM, Platform};
use super::play_stats::blocking;
use super::settings::Theme;
use super::{AppState, CmdResult};
use crate::i18n::{self, Lang};
use crate::store::Store;
use crate::version;

const HIGHLIGHTS: &str = include_str!("../../highlights.json");
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Last version whose highlights were seen here.
const KEY_SEEN: &str = "whatsNew.seen";
/// Noted for a database older than this key: an update, with everything still to see.
const NOTHING_SEEN: &str = "0.0.0";
/// After many skipped versions, only the newest highlights: the version log has the rest.
const MAX_SHOWN: usize = 6;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    highlights: Vec<Entry>,
}

/// A highlight as written in `changes/highlights/`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    /// Absent: every platform.
    platforms: Option<Vec<Target>>,
    /// Name of an icon of the UI, or a theme shown as a thumbnail: one of the two.
    icon: Option<String>,
    theme: Option<Theme>,
    /// Action of the UI's registry run by the button, whose text is in `fr` and `en`.
    action: Option<String>,
    fr: Text,
    en: Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    title: String,
    text: String,
    button: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Target {
    Desktop,
    Windows,
    Linux,
    MacOs,
    Android,
}

impl Target {
    fn covers(self, platform: Platform) -> bool {
        match self {
            Self::Desktop => platform != Platform::Android,
            Self::Windows => platform == Platform::Windows,
            Self::Linux => platform == Platform::Linux,
            Self::MacOs => platform == Platform::MacOs,
            Self::Android => platform == Platform::Android,
        }
    }
}

/// A highlight as shown, in the current language.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct Highlight {
    pub title: String,
    pub text: String,
    /// Name of an icon; `null` with a `theme`.
    pub icon: Option<String>,
    /// Theme shown as a thumbnail instead of an icon.
    pub theme: Option<Theme>,
    /// Action of the registry run by the button.
    pub action: Option<String>,
    pub button: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct WhatsNew {
    /// Not seen yet, newest version first: to show once.
    pub unseen: Vec<Highlight>,
    /// Those of the last version that has some for this platform, to show again on demand.
    pub latest: Vec<Highlight>,
}

impl Entry {
    fn shown(&self, platform: Platform, lang: Lang) -> Option<Highlight> {
        if let Some(targets) = &self.platforms
            && !targets.iter().any(|t| t.covers(platform))
        {
            return None;
        }
        let text = match lang {
            Lang::Fr => &self.fr,
            Lang::En => &self.en,
        };
        Some(Highlight {
            title: text.title.clone(),
            text: text.text.clone(),
            icon: self.icon.clone(),
            theme: self.theme,
            action: self.action.clone(),
            button: text.button.clone(),
        })
    }
}

/// `releases` from newest to oldest, as in the file.
fn select(releases: &[Release], seen: &str, platform: Platform, lang: Lang) -> WhatsNew {
    let shown = |release: &Release| -> Vec<Highlight> {
        let entries = release.highlights.iter();
        entries.filter_map(|e| e.shown(platform, lang)).collect()
    };
    let seen = version::parse(seen);
    WhatsNew {
        unseen: releases
            .iter()
            .filter(|r| version::parse(&r.version) > seen)
            .flat_map(shown)
            .take(MAX_SHOWN)
            .collect(),
        latest: releases
            .iter()
            .map(shown)
            .find(|highlights| !highlights.is_empty())
            .unwrap_or_default(),
    }
}

/// Notes the first launch, right after the database is opened and before anything is written there.
/// Versions up to 0.9.0 did not keep `KEY_SEEN`: a missing key is a first install only if nothing
/// else was ever saved.
pub(crate) fn at_launch(store: Option<&Store>) {
    if let Some(store) = store
        && let Err(e) = note_first_launch(store)
    {
        tracing::warn!("highlights: first launch not noted: {e}");
    }
}

fn note_first_launch(store: &Store) -> crate::store::Result<()> {
    if store.get_setting::<String>(KEY_SEEN)?.is_some() {
        return Ok(());
    }
    let seen = if store.is_new()? {
        CURRENT_VERSION
    } else {
        NOTHING_SEEN
    };
    store.set_setting(KEY_SEEN, &seen)
}

/// Never goes down: an older version installed again shows nothing, nor the newer one after it.
fn mark_seen(store: &Store, version: &str) -> crate::store::Result<()> {
    let seen: Option<String> = store.get_setting(KEY_SEEN)?;
    if seen.is_some_and(|seen| version::parse(&seen) >= version::parse(version)) {
        return Ok(());
    }
    store.set_setting(KEY_SEEN, &version)
}

/// The embedded ones, or those the demo app was started with.
fn releases() -> serde_json::Result<Vec<Release>> {
    #[cfg(all(desktop, feature = "e2e"))]
    if let Some(given) = crate::e2e::highlights() {
        return serde_json::from_str(&given);
    }
    serde_json::from_str(HIGHLIGHTS)
}

/// Highlights of this platform, in the current language.
#[tauri::command]
pub async fn whats_new(state: State<'_, AppState>) -> CmdResult<WhatsNew> {
    let releases = releases().map_err(super::err)?;
    let seen = match &state.store {
        Some(store) => blocking(store, |s| s.get_setting::<String>(KEY_SEEN)).await?,
        None => None,
    };
    // Without a database, nothing would say that they were seen: not shown at every launch.
    let seen = seen.as_deref().unwrap_or(CURRENT_VERSION);
    Ok(select(&releases, seen, CURRENT_PLATFORM, i18n::current()))
}

/// The dialog was closed: nothing to show until the next update.
#[tauri::command]
pub async fn mark_whats_new_seen(state: State<'_, AppState>) -> CmdResult<()> {
    match &state.store {
        Some(store) => blocking(store, |s| mark_seen(s, CURRENT_VERSION)).await,
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
        { "version": "0.11.0", "highlights": [
            { "platforms": ["android"], "icon": "car",
              "fr": { "title": "Voiture", "text": "…" }, "en": { "title": "Car", "text": "…" } }
        ] },
        { "version": "0.10.0", "highlights": [
            { "platforms": ["desktop"], "icon": "pin", "action": "go.library",
              "fr": { "title": "Épingles", "text": "Glissez.", "button": "Ouvrir" },
              "en": { "title": "Pins", "text": "Drag.", "button": "Open" } },
            { "theme": "neumorph-dark",
              "fr": { "title": "Thème", "text": "…" }, "en": { "title": "Theme", "text": "…" } }
        ] },
        { "version": "0.9.0", "highlights": [
            { "platforms": ["macos", "linux"], "icon": "star",
              "fr": { "title": "Vieux", "text": "…" }, "en": { "title": "Old", "text": "…" } }
        ] }
    ]"#;

    fn sample() -> Vec<Release> {
        serde_json::from_str(SAMPLE).unwrap()
    }

    fn titles(highlights: &[Highlight]) -> Vec<&str> {
        highlights.iter().map(|h| h.title.as_str()).collect()
    }

    fn unseen(seen: &str, platform: Platform) -> Vec<String> {
        let found = select(&sample(), seen, platform, Lang::En);
        found.unseen.into_iter().map(|h| h.title).collect()
    }

    #[test]
    fn shows_what_came_since_the_version_seen() {
        assert_eq!(unseen("0.9.0", Platform::Windows), ["Pins", "Theme"]);
        // Several versions skipped: all of them, newest first.
        assert_eq!(unseen("0.9.0", Platform::Android), ["Car", "Theme"]);
        assert_eq!(unseen("0.0.0", Platform::MacOs), ["Pins", "Theme", "Old"]);
        // Compared as numbers, and nothing for this platform in the last version.
        assert!(unseen("0.10.0", Platform::Windows).is_empty());
        // An older version installed again.
        assert!(unseen("0.12.0", Platform::Android).is_empty());
    }

    #[test]
    fn the_latest_ones_stay_within_reach() {
        let found = select(&sample(), "0.11.0", Platform::Linux, Lang::Fr);
        assert!(found.unseen.is_empty());
        assert_eq!(titles(&found.latest), ["Épingles", "Thème"]);
        assert_eq!(found.latest[0].button.as_deref(), Some("Ouvrir"));
        assert_eq!(found.latest[0].action.as_deref(), Some("go.library"));
        assert_eq!(found.latest[1].theme, Some(Theme::NeumorphDark));
        assert_eq!(
            select(&[], "0.0.0", Platform::Linux, Lang::Fr),
            WhatsNew::default()
        );
    }

    #[test]
    fn long_absence_shows_only_the_newest() {
        let one = r#"{ "icon": "star", "fr": { "title": "t", "text": "x" },
                       "en": { "title": "t", "text": "x" } }"#;
        let release = |version: &str| {
            let entries = [one; 4].join(",");
            format!(r#"{{ "version": "{version}", "highlights": [{entries}] }}"#)
        };
        let text = format!("[{},{}]", release("0.11.0"), release("0.10.0"));
        let releases: Vec<Release> = serde_json::from_str(&text).unwrap();
        let found = select(&releases, "0.9.0", Platform::Windows, Lang::En);
        assert_eq!(found.unseen.len(), MAX_SHOWN);
        assert_eq!(found.latest.len(), 4);
    }

    fn seen(store: &Store) -> String {
        store.get_setting(KEY_SEEN).unwrap().unwrap()
    }

    #[test]
    fn first_install_has_nothing_to_catch_up_on() {
        let store = Store::in_memory().unwrap();
        note_first_launch(&store).unwrap();
        assert_eq!(seen(&store), CURRENT_VERSION);
    }

    #[test]
    fn update_from_a_version_without_the_key_shows_everything() {
        let store = Store::in_memory().unwrap();
        store
            .set_setting("ui.settings", &serde_json::json!({}))
            .unwrap();
        note_first_launch(&store).unwrap();
        assert_eq!(seen(&store), NOTHING_SEEN);
        // Closed before the dialog was: the next launch does not take it for a first install.
        note_first_launch(&store).unwrap();
        assert_eq!(seen(&store), NOTHING_SEEN);
    }

    #[test]
    fn seen_version_only_goes_up() {
        let store = Store::in_memory().unwrap();
        mark_seen(&store, "0.10.0").unwrap();
        mark_seen(&store, "0.9.0").unwrap();
        assert_eq!(seen(&store), "0.10.0");
        note_first_launch(&store).unwrap();
        assert_eq!(seen(&store), "0.10.0");
        mark_seen(&store, "0.11.0").unwrap();
        assert_eq!(seen(&store), "0.11.0");
    }

    /// What the types do not say. The names of icons and actions are checked by the UI's tests
    /// (`src/lib/highlights.test.ts`).
    fn check(entry: &Entry, at: &str) {
        assert!(
            entry.icon.is_some() != entry.theme.is_some(),
            "{at}: an icon or a theme, one of the two"
        );
        assert!(
            entry.platforms.as_ref().is_none_or(|p| !p.is_empty()),
            "{at}: no platform (leave `platforms` out for all of them)"
        );
        for (lang, text) in [("fr", &entry.fr), ("en", &entry.en)] {
            let length = |s: &str| s.trim().chars().count();
            assert!(
                (1..=60).contains(&length(&text.title)),
                "{at}: {lang}.title"
            );
            assert!((1..=240).contains(&length(&text.text)), "{at}: {lang}.text");
            assert_eq!(
                text.button.as_deref().map(|b| length(b) > 0),
                entry.action.as_ref().map(|_| true),
                "{at}: {lang}.button goes with an action"
            );
        }
    }

    #[test]
    fn embedded_highlights_are_valid() {
        let releases: Vec<Release> = serde_json::from_str(HIGHLIGHTS).unwrap();
        let versions: Vec<_> = releases
            .iter()
            .map(|r| version::parse(&r.version).expect(&r.version))
            .collect();
        assert!(
            versions.windows(2).all(|pair| pair[0] > pair[1]),
            "newest version first, each once: {versions:?}"
        );
        assert!(versions.first() <= version::parse(CURRENT_VERSION).as_ref());
        for release in &releases {
            assert!(!release.highlights.is_empty(), "{}", release.version);
            for entry in &release.highlights {
                check(entry, &format!("{} {:?}", release.version, entry.en.title));
            }
        }
    }

    #[test]
    fn pending_highlights_are_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../changes/highlights");
        // Only there between two releases, when one is waiting.
        let Ok(files) = std::fs::read_dir(dir) else {
            return;
        };
        for file in files {
            let path = file.unwrap().path();
            let at = path.display().to_string();
            assert!(path.extension().is_some_and(|e| e == "json"), "{at}");
            let text = std::fs::read_to_string(&path).unwrap();
            let entry: Entry = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{at}: {e}"));
            check(&entry, &at);
        }
    }
}
