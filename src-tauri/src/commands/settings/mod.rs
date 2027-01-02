//! Settings: interface and playback in SQLite (table `kv`, separate keys). The playback
//! commands are in `playback.rs`, platform and launch at startup in `system.rs`.

pub mod accent;
pub mod backup;
#[cfg(desktop)]
pub mod discord;
pub mod eggs;
pub mod equalizer;
pub mod favorites;
pub mod global_shortcuts;
pub mod home_layout;
pub mod library_tree;
pub mod pins;
pub mod playback;
pub mod sorts;
pub mod system;
pub mod theme_options;
pub mod toggles;
pub mod zoom;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use super::{AppState, CmdResult, err};
use crate::content::ContentFilter;
use crate::i18n::{self, Lang, LanguagePref, tr};
use crate::store::Store;
use accent::Accents;
use eggs::EasterEggs;
use home_layout::{HomeLayout, SectionPref};
use library_tree::LibraryTree;
use pins::Pin;
use sorts::{ListSort, TrackSort};
use theme_options::{ControlStyle, IconStyle, ThemeMode, ThemeOptionsByFamily};
use toggles::DefaultOn;
use zoom::Zoom;

pub(super) const KEY_UI: &str = "ui.settings";

pub(super) static UI_SETTINGS_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum Theme {
    /// Frosted glass over the cover, colors tuned to the album.
    #[default]
    Seaglass,
    /// Light version of Seaglass, white frosted glass (#513).
    #[serde(rename = "seaglass-light")]
    SeaglassLight,
    /// Dark and dense console, signal path up front.
    Studio,
    /// Light version of Studio, paper white console (#513).
    #[serde(rename = "studio-light")]
    StudioLight,
    /// Light, editorial, large typography.
    Atelier,
    /// Dark version of Atelier, warm black paper (#513).
    #[serde(rename = "atelier-dark")]
    AtelierDark,
    /// Acid neons, liquid chrome and holograms on black.
    Acidwave,
    /// Dreamy vector landscape, flat pastels and floating objects.
    Surreal,
    /// Dark version of Surrealism, the landscape by moonlight (#513).
    #[serde(rename = "surreal-dark")]
    SurrealDark,
    /// Hopeful, green future: light, deep greens, solar gold (gitea#65).
    Solarpunk,
    /// Dark version of Solarpunk, the garden at night (#513).
    #[serde(rename = "solarpunk-dark")]
    SolarpunkDark,
    /// Neon city and targeting interface: yellow, cyan, magenta, cut corners (gitea#66).
    Cyberpunk,
    /// Soft tone-on-tone reliefs, light: raised controls, flat lists (gitea#67).
    Neumorph,
    /// Dark version of Neumorphism, graphite (gitea#67).
    #[serde(rename = "neumorph-dark")]
    NeumorphDark,
    /// Monochrome CRT screen, all monospace; the accent is the phosphor color (gitea#68).
    Terminal,
    /// Light version of Terminal, its printout on listing paper (#513).
    #[serde(rename = "terminal-light")]
    TerminalLight,
    /// Risograph-printed zine: paper, two inks, halftone, misregistration (gitea#69).
    Riso,
    /// Dark version of Risograph, fluorescent inks on black paper (#513).
    #[serde(rename = "riso-dark")]
    RisoDark,
    /// Bauhaus poster: grid, primaries, geometric shapes (gitea#70).
    Bauhaus,
    /// Dark version of Bauhaus, black paper (#513).
    #[serde(rename = "bauhaus-dark")]
    BauhausDark,
    /// Aircraft livery spec sheet: glacier blue, slate, signal yellow (gitea#101).
    Aero,
    /// Dark version of Aero, pale ink on slate (#513).
    #[serde(rename = "aero-dark")]
    AeroDark,
    /// Neo-retro bodywork in satin aluminum, amber pixel lights, light (gitea#175).
    Alloy,
    /// Dark version of Alloy, gunmetal (gitea#175).
    #[serde(rename = "alloy-dark")]
    AlloyDark,
    /// OLED black: pure black background, thin rules, no blur or decor; only the cover in
    /// color (gitea#338).
    Midnight,
    /// Japanese print: washi paper, indigo ink, vermilion seal, flat waves (gitea#338).
    Estampe,
    /// Dark version of Estampe, a night scene under the moon (#513).
    #[serde(rename = "estampe-dark")]
    EstampeDark,
    /// Art deco: midnight blue, gold rules, corner fans, cartouches with cut corners (gitea#338).
    Artdeco,
    /// Light version of Art deco, navy ink and gold on ivory paper (#513).
    #[serde(rename = "artdeco-light")]
    ArtdecoLight,
    /// 70s-80s hi-fi: walnut, burnt orange, amplifier faces, reels and VU meters (gitea#338).
    Cassette,
    /// Light version of Cassette, blond wood and cream front panels (#513).
    #[serde(rename = "cassette-light")]
    CassetteLight,
    /// The movie theater: theater black, red velvet, ivory title cards (gitea#339).
    Seance,
    /// Spaceship screens of 70s-80s sci-fi: amber, numbered blocks, indicator lights (gitea#339).
    Onboard,
    /// Light version of Ship Computer, ivory plastic (#513).
    #[serde(rename = "onboard-light")]
    OnboardLight,
    /// Film noir: strict black and white, venetian blinds, typewriter (gitea#339).
    Noir,
    /// Grand hotel: pastel, symmetrical comedy, dusty pink and burgundy, cartouches (gitea#339).
    Hotel,
    /// Dark version of Grand hotel, burgundy walls (#513).
    #[serde(rename = "hotel-dark")]
    HotelDark,
    /// Desert: sand, ochres, low horizon, a rare deep blue accent (gitea#339).
    Desert,
    /// Dark version of Desert, moonlit dunes (#513).
    #[serde(rename = "desert-dark")]
    DesertDark,
    /// Cut-paper title sequence of the 50s-60s: black paper, orange and red cutouts (gitea#339).
    Generique,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct UiSettings {
    pub theme: Theme,
    /// Light, dark, or the system's mode (#513); never chosen: the one of `theme`.
    pub theme_mode: Option<ThemeMode>,
    /// Choices a theme keeps for itself, by family (#513).
    pub theme_options: ThemeOptionsByFamily,
    /// Order and hidden sections of the home page (gitea#21, gitea#22).
    pub home: HomeLayout,
    /// Sidebar shortcuts, in display order (gitea#10).
    pub pins: Vec<Pin>,
    /// Accent color chosen for each theme (`#rrggbb` or `cover`, gitea#23, gitea#250, #528); a theme not there: the accent
    /// of its CSS.
    #[serde(deserialize_with = "accent::accents")]
    pub accents: Accents,
    /// Former single color (before 0.4.104): only read, stored in `accents` under `theme` by
    /// `migrate_accent`.
    #[serde(skip_serializing, deserialize_with = "accent::legacy")]
    #[cfg_attr(test, ts(skip))]
    accent: Option<String>,
    /// Favorite themes (gitea#390), family ids, at the top of the settings gallery.
    #[serde(deserialize_with = "favorites::favorites")]
    pub favorite_themes: Vec<Theme>,
    /// App language (gitea#7); `system` follows Windows' display language.
    pub language: LanguagePref,
    /// Sort remembered per playlist and for the liked tracks, newest first (gitea#93).
    pub sorts: Vec<ListSort>,
    /// Closing the main window: quit, or minimize to the notification area (gitea#83).
    pub close_action: CloseAction,
    /// Discord presence (gitea#215): show the current track to one's contacts. Off by default.
    pub discord: bool,
    /// Interface size in percent (gitea#337), specific to each device; one value of `zoom::LEVELS`.
    pub zoom: Zoom,
    /// Interface animations (gitea#351): follow the system, reduce them or keep them.
    pub motion: Motion,
    /// Interface easter eggs (gitea#399), on by default.
    pub easter_eggs: EasterEggs,
    /// Content hidden from what the service offers (gitea#368).
    pub content: ContentFilter,
    /// Global keyboard shortcuts (gitea#413, desktop), off by default.
    pub global_shortcuts: global_shortcuts::GlobalShortcuts,
    /// Periodic update check (gitea#452), on by default. Without a built-in update address, the
    /// switch is not offered.
    pub auto_updates: DefaultOn,
    /// Jam (gitea#452): off, it disappears from the UI (Settings, "Now playing").
    pub jam: DefaultOn,
    /// Notification of the followed artists' new releases (gitea#435). Off by default.
    pub release_notifications: bool,
    /// Android (#192): hardware volume buttons adjust the linked PC's volume while the app is open.
    pub remote_volume_keys: bool,
    /// Desktop (#444): the next track under the current one in the player bar. Off by default. Like the
    /// other choices of `ThemeOptions`, for the themes that are not in `theme_options`.
    pub show_next_track: bool,
    /// Desktop (#470): the cover of the current track at the bottom of the sidebar, rather than in the
    /// player bar. Off by default.
    pub sidebar_cover: bool,
    /// Desktop (#474): the current line of the lyrics above the player bar. Off by default.
    pub lyrics_caption: bool,
    /// Desktop (#512): the signal path in the player bar, in every theme. The theme's own by default.
    pub bar_signal_path: BarSignalPath,
    /// Play button, progress bar and volume (#527), in every theme. The theme's own by default.
    pub controls: ControlStyle,
    /// Weight of the icons (#527), in every theme. The theme's own by default.
    pub icons: IconStyle,
    /// Desktop (#473): panels open in "Now playing", as they were left. None by default.
    pub now_playing_panel: Option<NowPlayingPanel>,
    /// Desktop (#469): what is open in the library tree of the sidebar. Closed by default.
    pub library_tree: LibraryTree,
}

/// Side panels of "Now playing"; `Both` side by side in a wide window only (gitea#119), elsewhere it
/// shows the lyrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum NowPlayingPanel {
    Queue,
    Lyrics,
    Both,
}

/// Signal path in the player bar (#512). `Theme`: detailed in Studio, compact elsewhere. A narrow
/// window has no room for the detailed one: the UI shows the compact one there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum BarSignalPath {
    #[default]
    Theme,
    Detailed,
    Compact,
}

/// `System` follows the system's "reduce animations" (`prefers-reduced-motion`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum Motion {
    #[default]
    System,
    Reduced,
    Full,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum CloseAction {
    #[cfg_attr(not(target_os = "macos"), default)]
    Quit,
    /// Hides the window, the app keeps running. By default on macOS (#371), where closing a window
    /// does not quit: its Dock icon shows it again.
    #[cfg_attr(target_os = "macos", default)]
    Tray,
}

impl UiSettings {
    /// Stores the former single color under the theme saved with it, without overwriting a
    /// color already chosen for that theme.
    pub(crate) fn migrate_accent(&mut self) {
        if let Some(color) = self.accent.take() {
            self.accents.entry(self.theme).or_insert(color);
        }
    }

    /// Passes on the settings the backend reads outside the commands (closing the window).
    pub(crate) fn apply_to_backend(&self) {
        self.content.apply();
        crate::servers::set_auto_updates(self.auto_updates.0);
        crate::jam::set_enabled(self.jam.0);
        crate::commands::feed_alerts::set_enabled(self.release_notifications);
        #[cfg(desktop)]
        crate::integrations::tray::set_close_to_tray(self.close_action == CloseAction::Tray);
        #[cfg(desktop)]
        crate::integrations::discord::set_enabled(self.discord);
    }
}

/// Saved settings; a field that cannot be read (another version's value) takes its default
/// (`Store::load_fields`).
pub(crate) fn load_from(store: Option<&Store>) -> UiSettings {
    let Some(store) = store else {
        return UiSettings::default();
    };
    try_load(store).unwrap_or_else(|e| {
        tracing::warn!("interface settings not read, using defaults: {e}");
        UiSettings::default()
    })
}

fn try_load(store: &Store) -> crate::store::Result<UiSettings> {
    let mut settings: UiSettings = store.load_fields(KEY_UI, |_| {})?;
    settings.migrate_accent();
    settings.home.shorten();
    Ok(settings)
}

/// The settings without what belongs to an account (#408): its pins, the sorts of its lists, and its
/// open folders (#469).
pub(super) fn without_account(store: &Store) -> crate::store::Result<UiSettings> {
    let mut settings = try_load(store)?;
    settings.pins.clear();
    settings.sorts.clear();
    settings.library_tree.folders.clear();
    Ok(settings)
}

/// `load_from`, off the async workers: a read may wait on SQLite's lock (#269).
pub(crate) async fn read(state: &AppState) -> UiSettings {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || load_from(store.as_deref()))
        .await
        .unwrap_or_default()
}

/// `read` for a command that then saves: a database that cannot be read is an error, otherwise
/// the defaults would replace every setting still in it.
pub(super) async fn read_to_change(state: &AppState) -> CmdResult<UiSettings> {
    let Some(store) = state.store.clone() else {
        return Err(no_database());
    };
    tokio::task::spawn_blocking(move || try_load(&store))
        .await
        .map_err(err)?
        .map_err(err)
}

fn no_database() -> String {
    tr(
        "base SQLite indisponible, réglage non enregistré",
        "SQLite database unavailable, setting not saved",
    )
    .into()
}

/// Saves off the async workers, like `read` (#269).
async fn save(state: &AppState, settings: &UiSettings) -> CmdResult<()> {
    let Some(store) = state.store.clone() else {
        return Err(no_database());
    };
    let settings = settings.clone();
    tokio::task::spawn_blocking(move || store.set_setting(KEY_UI, &settings))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
pub async fn ui_settings(state: State<'_, AppState>) -> CmdResult<UiSettings> {
    // A database that cannot be read is an error: the page would show the defaults, and its next
    // save would replace every setting with them (#350).
    match &state.store {
        Some(_) => read_to_change(&state).await,
        None => Ok(UiSettings::default()),
    }
}

/// Deserializing `settings` validates the theme: an unknown value is refused.
#[tauri::command]
pub async fn set_ui_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: UiSettings,
) -> CmdResult<()> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    settings.pins = pins::normalize(settings.pins).map_err(err)?;
    if !sorts::are_valid(&settings.sorts) {
        return Err(sorts::SortError::InvalidList.to_string());
    }
    settings.sorts = sorts::normalize(settings.sorts);
    settings.library_tree = settings.library_tree.normalize();
    if !backup::home_valid(&settings.home) {
        return Err(tr("mise en page d'accueil invalide", "invalid home layout").into());
    }
    store_and_apply(&app, &state, &settings).await?;
    super::shortcuts::sync(&settings.pins);
    crate::integrations::notify_car_library_changed("root");
    Ok(())
}

/// Saves the interface settings and passes on those that act outside the UI (language of
/// the messages, closing the window, Discord, zoom). Also used by the import (gitea#352).
async fn store_and_apply(
    app: &AppHandle,
    state: &AppState,
    settings: &UiSettings,
) -> CmdResult<()> {
    save(state, settings).await?;
    set_language_now(app, state, settings.language.resolve()).await;
    // New release notifications turned on: Android 13+ and macOS ask for the permission.
    if settings.release_notifications && !crate::commands::feed_alerts::enabled() {
        crate::integrations::notify::request_permission(app);
    }
    settings.apply_to_backend();
    // Jam turned off: the running one stops.
    if !settings.jam.0 {
        app.state::<crate::jam::JamState>().stop();
    }
    #[cfg(desktop)]
    zoom::apply(app, settings.zoom);
    #[cfg(desktop)]
    crate::integrations::hotkeys::apply(app, &settings.global_shortcuts);
    app.state::<crate::handoff::remote::RemoteControlState>()
        .set_volume_keys_enabled(app, settings.remote_volume_keys);
    Ok(())
}

/// Global shortcuts (gitea#413): whether they are possible here, and the actions whose
/// combination could not be registered (taken by another app).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct GlobalShortcutsStatus {
    available: bool,
    failed: Vec<global_shortcuts::GlobalAction>,
}

#[tauri::command]
pub async fn global_shortcuts_status(app: AppHandle) -> CmdResult<GlobalShortcutsStatus> {
    #[cfg(desktop)]
    return Ok(GlobalShortcutsStatus {
        available: crate::integrations::hotkeys::available(&app),
        failed: crate::integrations::hotkeys::failed(),
    });
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(GlobalShortcutsStatus {
            available: false,
            failed: Vec::new(),
        })
    }
}

/// Effective language: the setting's, or the system's for `system`.
#[tauri::command]
pub async fn language() -> CmdResult<Lang> {
    Ok(i18n::current())
}

/// Saves the language setting, applies it to the backend's messages and to the `locale` of
/// TIDAL requests, and returns the effective language.
#[tauri::command]
pub async fn set_language(
    app: AppHandle,
    state: State<'_, AppState>,
    language: LanguagePref,
) -> CmdResult<Lang> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    let mut settings = read_to_change(&state).await?;
    settings.language = language;
    save(&state, &settings).await?;
    let lang = language.resolve();
    set_language_now(&app, &state, lang).await;
    // Translated labels of the icon's shortcuts (gitea#335).
    super::shortcuts::sync(&settings.pins);
    crate::integrations::notify_car_library_changed("root");
    Ok(lang)
}

/// Language of the backend's messages; when it changes, the player's observers redraw their
/// labels at once (tray menu, thumbnail toolbar), not at the next change of the player (#269).
/// The menu bar of macOS (#371) follows too.
async fn set_language_now(app: &AppHandle, state: &AppState, lang: Lang) {
    if i18n::current() == lang {
        return;
    }
    i18n::set(lang);
    let _ = state.player.send(crate::player::Cmd::Relabel).await;
    #[cfg(target_os = "macos")]
    crate::integrations::menu_bar::refresh(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Saves the order and hiding of the sections shown on the home page (in screen order);
/// sections missing from the feed keep their setting. Returns the saved layout, which the UI
/// copies into its settings.
#[tauri::command]
pub async fn set_home_layout(
    state: State<'_, AppState>,
    sections: Vec<SectionPref>,
) -> CmdResult<HomeLayout> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    let mut settings = read_to_change(&state).await?;
    settings.home.update(&sections).map_err(err)?;
    save(&state, &settings).await?;
    Ok(settings.home)
}

/// Shows or hides the home page's "Featured" banner (gitea#185).
#[tauri::command]
pub async fn set_home_featured(state: State<'_, AppState>, shown: bool) -> CmdResult<HomeLayout> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    let mut settings = read_to_change(&state).await?;
    settings.home.featured_hidden = !shown;
    save(&state, &settings).await?;
    Ok(settings.home)
}

/// Back to the feed's order, with no hidden section, "Featured" banner included.
#[tauri::command]
pub async fn reset_home_layout(state: State<'_, AppState>) -> CmdResult<HomeLayout> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    let mut settings = read_to_change(&state).await?;
    settings.home = HomeLayout::default();
    save(&state, &settings).await?;
    Ok(settings.home)
}

/// Replaces the sidebar pins; returns the saved list (validated, without duplicates), which
/// the UI copies into its settings.
#[tauri::command]
pub async fn set_pins(state: State<'_, AppState>, pins: Vec<Pin>) -> CmdResult<Vec<Pin>> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    let mut settings = read_to_change(&state).await?;
    settings.pins = pins::normalize(pins).map_err(err)?;
    save(&state, &settings).await?;
    super::shortcuts::sync(&settings.pins);
    crate::integrations::notify_car_library_changed("pins");
    Ok(settings.pins)
}

/// Remembers a list's sort (playlist uuid or `likedTracks`), or forgets it with `null`;
/// returns the saved sorts, which the UI copies into its settings.
#[tauri::command]
pub async fn set_list_sort(
    state: State<'_, AppState>,
    list: String,
    sort: Option<TrackSort>,
) -> CmdResult<Vec<ListSort>> {
    let _guard = UI_SETTINGS_LOCK.lock().await;
    let mut settings = read_to_change(&state).await?;
    sorts::update(&mut settings.sorts, &list, sort).map_err(err)?;
    save(&state, &settings).await?;
    Ok(settings.sorts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The identifiers saved for the light and dark variants, also known to the UI (#513).
    #[test]
    fn light_and_dark_variants_are_read() {
        for (id, theme) in [
            ("studio-light", Theme::StudioLight),
            ("atelier-dark", Theme::AtelierDark),
            ("terminal-light", Theme::TerminalLight),
            ("riso-dark", Theme::RisoDark),
            ("aero-dark", Theme::AeroDark),
            ("estampe-dark", Theme::EstampeDark),
            ("onboard-light", Theme::OnboardLight),
            ("hotel-dark", Theme::HotelDark),
            ("seaglass-light", Theme::SeaglassLight),
            ("surreal-dark", Theme::SurrealDark),
            ("solarpunk-dark", Theme::SolarpunkDark),
            ("artdeco-light", Theme::ArtdecoLight),
            ("cassette-light", Theme::CassetteLight),
            ("desert-dark", Theme::DesertDark),
        ] {
            let s: UiSettings = serde_json::from_str(&format!(r#"{{"theme":"{id}"}}"#)).unwrap();
            assert_eq!(s.theme, theme);
        }
    }

    #[test]
    fn unknown_theme_is_rejected_and_missing_fields_default() {
        assert!(serde_json::from_str::<UiSettings>(r#"{"theme":"neon"}"#).is_err());
        let s: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.theme, Theme::Seaglass);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"studio"}"#).unwrap();
        assert_eq!(s.theme, Theme::Studio);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"acidwave"}"#).unwrap();
        assert_eq!(s.theme, Theme::Acidwave);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"surreal"}"#).unwrap();
        assert_eq!(s.theme, Theme::Surreal);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"solarpunk"}"#).unwrap();
        assert_eq!(s.theme, Theme::Solarpunk);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"cyberpunk"}"#).unwrap();
        assert_eq!(s.theme, Theme::Cyberpunk);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"neumorph"}"#).unwrap();
        assert_eq!(s.theme, Theme::Neumorph);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"neumorph-dark"}"#).unwrap();
        assert_eq!(s.theme, Theme::NeumorphDark);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"terminal"}"#).unwrap();
        assert_eq!(s.theme, Theme::Terminal);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"riso"}"#).unwrap();
        assert_eq!(s.theme, Theme::Riso);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"bauhaus"}"#).unwrap();
        assert_eq!(s.theme, Theme::Bauhaus);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"bauhaus-dark"}"#).unwrap();
        assert_eq!(s.theme, Theme::BauhausDark);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"aero"}"#).unwrap();
        assert_eq!(s.theme, Theme::Aero);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"alloy"}"#).unwrap();
        assert_eq!(s.theme, Theme::Alloy);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"alloy-dark"}"#).unwrap();
        assert_eq!(s.theme, Theme::AlloyDark);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"midnight"}"#).unwrap();
        assert_eq!(s.theme, Theme::Midnight);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"estampe"}"#).unwrap();
        assert_eq!(s.theme, Theme::Estampe);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"artdeco"}"#).unwrap();
        assert_eq!(s.theme, Theme::Artdeco);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"cassette"}"#).unwrap();
        assert_eq!(s.theme, Theme::Cassette);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"seance"}"#).unwrap();
        assert_eq!(s.theme, Theme::Seance);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"onboard"}"#).unwrap();
        assert_eq!(s.theme, Theme::Onboard);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"noir"}"#).unwrap();
        assert_eq!(s.theme, Theme::Noir);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"hotel"}"#).unwrap();
        assert_eq!(s.theme, Theme::Hotel);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"desert"}"#).unwrap();
        assert_eq!(s.theme, Theme::Desert);
        let s: UiSettings = serde_json::from_str(r#"{"theme":"generique"}"#).unwrap();
        assert_eq!(s.theme, Theme::Generique);
    }

    #[test]
    fn close_action_default_follows_the_system() {
        let s: UiSettings = serde_json::from_str(r#"{"theme":"studio"}"#).unwrap();
        let expected = if cfg!(target_os = "macos") {
            CloseAction::Tray
        } else {
            CloseAction::Quit
        };
        assert_eq!(s.close_action, expected);
        let s: UiSettings = serde_json::from_str(r#"{"closeAction":"quit"}"#).unwrap();
        assert_eq!(s.close_action, CloseAction::Quit);
        let s: UiSettings = serde_json::from_str(r#"{"closeAction":"tray"}"#).unwrap();
        assert_eq!(s.close_action, CloseAction::Tray);
        assert!(serde_json::from_str::<UiSettings>(r#"{"closeAction":"hide"}"#).is_err());
        assert_eq!(
            s.motion,
            Motion::System,
            "animations: system by default (gitea#351)"
        );
        let s: UiSettings = serde_json::from_str(r#"{"motion":"reduced"}"#).unwrap();
        assert_eq!(s.motion, Motion::Reduced);
        assert!(serde_json::from_str::<UiSettings>(r#"{"motion":"none"}"#).is_err());
    }

    /// Settings saved before the customizable home page stay readable.
    #[test]
    fn no_panel_of_now_playing_until_one_was_opened() {
        let panel = |json: &str| {
            let read: UiSettings = serde_json::from_str(json).unwrap();
            let kept = serde_json::to_string(&read).unwrap();
            assert_eq!(serde_json::from_str::<UiSettings>(&kept).unwrap(), read);
            read.now_playing_panel
        };
        assert_eq!(panel("{}"), None);
        assert_eq!(panel(r#"{"nowPlayingPanel":null}"#), None);
        for (name, expected) in [
            ("queue", NowPlayingPanel::Queue),
            ("lyrics", NowPlayingPanel::Lyrics),
            ("both", NowPlayingPanel::Both),
        ] {
            assert_eq!(
                panel(&format!(r#"{{"nowPlayingPanel":"{name}"}}"#)),
                Some(expected)
            );
        }
    }

    #[test]
    fn home_layout_defaults_and_round_trips() {
        let s: UiSettings = serde_json::from_str(r#"{"theme":"atelier"}"#).unwrap();
        assert_eq!(s.home, HomeLayout::default());
        assert!(s.pins.is_empty());
        assert!(s.sorts.is_empty());
        assert!(s.accents.is_empty());
        let s: UiSettings =
            serde_json::from_str(r#"{"theme":"studio","home":{"order":["A","B"],"hidden":["B"]}}"#)
                .unwrap();
        assert_eq!(s.home.order, ["A", "B"]);
        assert!(s.home.hidden.contains("B"));
        let back: UiSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    /// The theme of a later version, read by this one: the pins and sorts stay.
    #[test]
    fn an_unknown_theme_keeps_the_other_settings() {
        let store = Store::in_memory().unwrap();
        let mut saved = UiSettings {
            close_action: CloseAction::Tray,
            ..UiSettings::default()
        };
        saved.home.featured_hidden = true;
        let mut json = serde_json::to_value(&saved).unwrap();
        json["theme"] = "from-a-later-version".into();
        store.set_setting(KEY_UI, &json).unwrap();
        let read = try_load(&store).unwrap();
        assert_eq!(read, saved);
    }

    #[test]
    fn an_unreadable_accent_leaves_the_others() {
        let store = Store::in_memory().unwrap();
        let saved = serde_json::json!({
            "accents": { "studio": "#ff5c8a", "a-later-theme": "#00ff00", "acidwave": "red" },
        });
        store.set_setting(KEY_UI, &saved).unwrap();
        let accents = try_load(&store).unwrap().accents;
        assert_eq!(
            accents.into_iter().collect::<Vec<_>>(),
            [(Theme::Studio, "#ff5c8a".into())]
        );
    }
}
