//! macOS menu bar (#371): the menus at the top of the screen, in the app's language. Tauri's default
//! ones are in English, without Settings nor anything of the player.
//!
//! What only the page knows how to do is sent to it (`menu-action`), which runs it through its action
//! registry. The page sees the keys before the menus and stops the ones it handles
//! (`src/lib/shortcuts.ts`): the accelerators below show them, and serve when no window is open.
//!
//! Compiled on every desktop so that it is type-checked there; used on macOS only.

use serde::{Deserialize, Serialize};
use tauri::menu::{
    AboutMetadata, HELP_SUBMENU_ID, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Emitter, Wry};

use super::{hotkeys, tray};
use crate::commands::mini_player;
use crate::commands::project::{self, ProjectPage};
use crate::commands::settings::global_shortcuts::GlobalAction;
use crate::i18n::tr;

/// Run by the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum MenuAction {
    Settings,
    Palette,
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

/// What an item of our own does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Choice {
    Page(MenuAction),
    /// Same as a global shortcut: player, window.
    Global(GlobalAction),
    MiniPlayer,
    Open(ProjectPage),
    Quit,
}

impl Choice {
    /// The item's identifier says what it does: nothing else to keep in step with the menus.
    fn id(self) -> String {
        serde_json::to_string(&self).unwrap_or_default()
    }

    /// `None` for another menu: the notification area icon's items come here too (Tauri sends every
    /// menu's events to every handler), and ours to its handler, which does not know them either.
    fn from_id(id: &str) -> Option<Self> {
        serde_json::from_str(id).ok()
    }
}

/// Puts the menus in place, in the current language.
pub fn install(app: &AppHandle) {
    if let Err(e) = build(app).and_then(|menu| app.set_menu(menu)) {
        tracing::warn!("menu bar: {e}");
    }
}

/// The language changed. Menus belong to the main thread.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || install(&handle)) {
        tracing::warn!("menu bar: {e}");
    }
}

pub fn on_event(app: &AppHandle, event: &MenuEvent) {
    match Choice::from_id(event.id().as_ref()) {
        Some(Choice::Page(action)) => {
            // The others only make sense on the page already on screen.
            if matches!(action, MenuAction::Settings | MenuAction::Palette) {
                tray::show_main(app);
            }
            if let Err(e) = app.emit("menu-action", action) {
                tracing::warn!("menu bar: UI unreachable: {e}");
            }
        }
        Some(Choice::Global(action)) => hotkeys::run(app, action),
        Some(Choice::MiniPlayer) => mini_player::open_in_background(app),
        Some(Choice::Open(page)) => {
            if let Err(e) = project::open(app, page) {
                tracing::warn!("menu bar: page not opened: {e}");
            }
        }
        Some(Choice::Quit) => app.exit(0),
        None => {}
    }
}

fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |choice: Choice, text: &str, keys: Option<&str>| {
        MenuItem::with_id(app, choice.id(), text, true, keys)
    };
    let page =
        |action: MenuAction, text: &str, keys: &str| item(Choice::Page(action), text, Some(keys));
    // Space and the arrows are not given: a menu would take them from the text fields.
    let global = |action: GlobalAction, text: &str| item(Choice::Global(action), text, None);
    let separator = || PredefinedMenuItem::separator(app);

    let info = app.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        // Holds the notice "Unofficial client, not affiliated with TIDAL".
        copyright: app.config().bundle.copyright.clone(),
        ..Default::default()
    };

    let seaglass = Submenu::with_items(
        app,
        "Seaglass",
        true,
        &[
            &PredefinedMenuItem::about(
                app,
                Some(tr("À propos de Seaglass", "About Seaglass")),
                Some(about),
            )?,
            &separator()?,
            &page(MenuAction::Settings, tr("Réglages…", "Settings…"), "Cmd+,")?,
            &separator()?,
            &PredefinedMenuItem::services(app, Some("Services"))?,
            &separator()?,
            &PredefinedMenuItem::hide(app, Some(tr("Masquer Seaglass", "Hide Seaglass")))?,
            &PredefinedMenuItem::hide_others(app, Some(tr("Masquer les autres", "Hide Others")))?,
            &PredefinedMenuItem::show_all(app, Some(tr("Tout afficher", "Show All")))?,
            &separator()?,
            // Not the system's item: that one quits without `ExitRequested`, where the mini player's
            // position is kept.
            &item(
                Choice::Quit,
                tr("Quitter Seaglass", "Quit Seaglass"),
                Some("Cmd+Q"),
            )?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        tr("Fichier", "File"),
        true,
        &[&PredefinedMenuItem::close_window(
            app,
            Some(tr("Fermer la fenêtre", "Close Window")),
        )?],
    )?;
    // Without this menu, ⌘C and ⌘V do nothing in the text fields.
    let edit = Submenu::with_items(
        app,
        tr("Édition", "Edit"),
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(tr("Annuler", "Undo")))?,
            &PredefinedMenuItem::redo(app, Some(tr("Rétablir", "Redo")))?,
            &separator()?,
            &PredefinedMenuItem::cut(app, Some(tr("Couper", "Cut")))?,
            &PredefinedMenuItem::copy(app, Some(tr("Copier", "Copy")))?,
            &PredefinedMenuItem::paste(app, Some(tr("Coller", "Paste")))?,
            &PredefinedMenuItem::select_all(app, Some(tr("Tout sélectionner", "Select All")))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        tr("Présentation", "View"),
        true,
        &[
            &page(
                MenuAction::Palette,
                tr("Palette de commandes", "Command Palette"),
                "Cmd+K",
            )?,
            &separator()?,
            // As in Safari and the Finder; the page also takes ⌘← and ⌘→ outside its text fields.
            &page(MenuAction::Back, tr("Page précédente", "Back"), "Cmd+[")?,
            &page(MenuAction::Forward, tr("Page suivante", "Forward"), "Cmd+]")?,
            &separator()?,
            // The numeric pad's name: the only one shown as "⌘+".
            &page(
                MenuAction::ZoomIn,
                tr("Agrandir", "Zoom In"),
                "Cmd+NumpadAdd",
            )?,
            &page(MenuAction::ZoomOut, tr("Réduire", "Zoom Out"), "Cmd+-")?,
            &page(
                MenuAction::ZoomReset,
                tr("Taille réelle", "Actual Size"),
                "Cmd+0",
            )?,
            &separator()?,
            &PredefinedMenuItem::fullscreen(
                app,
                Some(tr("Activer le mode plein écran", "Enter Full Screen")),
            )?,
        ],
    )?;
    let controls = Submenu::with_items(
        app,
        tr("Commandes", "Controls"),
        true,
        &[
            &global(
                GlobalAction::PlayPause,
                tr("Lecture / pause", "Play / Pause"),
            )?,
            &global(GlobalAction::Next, tr("Titre suivant", "Next Track"))?,
            &global(
                GlobalAction::Previous,
                tr("Titre précédent", "Previous Track"),
            )?,
            &separator()?,
            &global(
                GlobalAction::VolumeUp,
                tr("Augmenter le volume", "Volume Up"),
            )?,
            &global(
                GlobalAction::VolumeDown,
                tr("Diminuer le volume", "Volume Down"),
            )?,
            &separator()?,
            &global(
                GlobalAction::Like,
                tr("Aimer le titre en cours", "Like the Current Track"),
            )?,
        ],
    )?;
    let window = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        tr("Fenêtre", "Window"),
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some(tr("Placer dans le Dock", "Minimize")))?,
            &PredefinedMenuItem::maximize(app, Some(tr("Réduire/agrandir", "Zoom")))?,
            &separator()?,
            &item(
                Choice::MiniPlayer,
                tr("Mini-lecteur", "Mini Player"),
                Some("Shift+Cmd+M"),
            )?,
            &global(
                GlobalAction::ShowWindow,
                tr("Afficher Seaglass", "Show Seaglass"),
            )?,
        ],
    )?;
    let help = Submenu::with_id_and_items(
        app,
        HELP_SUBMENU_ID,
        tr("Aide", "Help"),
        true,
        &[
            &item(
                Choice::Open(ProjectPage::Website),
                tr("Site web de Seaglass", "Seaglass Website"),
                None,
            )?,
            &item(
                Choice::Open(ProjectPage::NewIssue),
                tr("Signaler un problème…", "Report an Issue…"),
                None,
            )?,
        ],
    )?;
    Menu::with_items(
        app,
        &[&seaglass, &file, &edit, &view, &controls, &window, &help],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_come_back_to_what_the_item_does() {
        for choice in [
            Choice::Page(MenuAction::ZoomIn),
            Choice::Global(GlobalAction::PlayPause),
            Choice::Open(ProjectPage::NewIssue),
            Choice::MiniPlayer,
            Choice::Quit,
        ] {
            assert_eq!(Choice::from_id(&choice.id()), Some(choice));
        }
    }

    #[test]
    fn items_of_the_icon_menu_are_not_ours() {
        for id in [
            "now",
            "play-pause",
            "next",
            "previous",
            "show",
            "mini",
            "quit",
        ] {
            assert_eq!(Choice::from_id(id), None, "{id}");
            assert_ne!(Choice::Quit.id(), id);
        }
    }
}
