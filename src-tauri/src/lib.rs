// The end-to-end test build (#111) swaps mpv for a fake engine: the mpv code it leaves unused
// is still the shipped one.
#![cfg_attr(feature = "e2e", allow(dead_code))]

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", test))]
mod apk_update;
mod batch;
mod commands;
mod content;
// End-to-end test build (#111): desktop only, never shipped. Compiled in tests for its own.
#[cfg(all(desktop, any(feature = "e2e", test)))]
#[cfg_attr(not(feature = "e2e"), allow(dead_code))]
mod e2e;
mod engine;
#[cfg(desktop)]
mod export;
mod foreign;
mod handoff;
mod i18n;
mod integrations;
mod jam;
mod logs;
#[cfg(any(target_os = "android", test))]
mod media3;
mod mpv;
mod player;
mod servers;
mod store;
mod text;
mod tidal;
mod tls;
#[cfg(desktop)]
mod updater;
mod utc;
mod version;

use std::sync::Arc;

use tauri::Manager;
#[cfg(desktop)]
use tauri::path::BaseDirectory;
#[cfg(desktop)]
use tauri::{RunEvent, WindowEvent};

use commands::AppState;
#[cfg(desktop)]
use integrations::{discord::accounts::Accounts, tray};
#[cfg(desktop)]
use mpv::process::ProcessGuard;
use store::Store;
use tidal::TidalClient;
#[cfg(desktop)]
use updater::UpdateState;

const DB_FILE: &str = "seaglass.db";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before anything reads a secret: the test build never sees the Credential Manager.
    #[cfg(all(desktop, feature = "e2e"))]
    e2e::init();
    logs::init();

    // The desktop single instance must be the first plugin: this one comes after.
    // Opening links in the system browser (gitea#188), called only from Rust
    // (`commands::project`): no permission of the plugin on the UI side.
    platform_builder(tauri::Builder::default())
        .plugin(tauri_plugin_opener::init())
        // Jam (gitea#25): stopped until the host starts it.
        .manage(jam::JamState::default())
        // Remote control (gitea#336): turned back on below if it was on.
        .manage(jam::remote::RemoteState::default())
        // In-app remote control of the linked computer (#176).
        .manage(handoff::remote::RemoteControlState::default())
        // Feed (gitea#415): keys of the last feed read.
        .manage(commands::feed::FeedState::default())
        .setup(|app| {
            #[cfg(target_os = "android")]
            if let Err(e) = android::init_tls() {
                tracing::error!("Android HTTPS verification unavailable: {e}");
            }
            #[cfg(target_os = "android")]
            android::install_keystore();
            // Before the rest: a crash further on already has its log on disk (gitea#192).
            logs::setup(app);
            let tidal = Arc::new(TidalClient::new()?);
            let store = open_store(app);
            // Before anything is written there: an empty database means a first install (#515).
            commands::whats_new::at_launch(store.as_deref());
            // Before the player: its toasts and the TIDAL requests follow the language.
            let ui_settings = commands::settings::load_from(store.as_deref());
            i18n::set(ui_settings.language.resolve());
            ui_settings.apply_to_backend();
            #[cfg(target_os = "macos")]
            integrations::menu_bar::install(app.handle());
            // Before the page asks for it (#310), after the language, which the requests follow.
            tidal.restore_at_launch();
            app.state::<handoff::remote::RemoteControlState>()
                .set_volume_keys_enabled(app.handle(), ui_settings.remote_volume_keys);
            // Before the remote control, whose tunnel goes through the relay (gitea#452).
            jam::relay_settings::load(store.as_deref());
            // Sending listens to ListenBrainz (gitea#431) and Last.fm (#154), if connected.
            integrations::scrobble::start(app.handle().clone(), store.clone(), tidal.sign_ins());
            // TIDAL play log (#34): listens reported so that they are counted.
            player::start_play_log(Arc::clone(&tidal), store.clone());
            commands::shortcuts::sync(&ui_settings.pins);
            #[cfg(desktop)]
            commands::settings::zoom::apply(app.handle(), ui_settings.zoom);
            #[cfg(desktop)]
            commands::settings::system::refresh_autostart(app.handle());
            #[cfg(desktop)]
            let mpv_process = Arc::new(ProcessGuard::default());
            #[cfg(desktop)]
            let launch = engine::Launch {
                conf: app
                    .path()
                    .resolve("mpv/seaglass.conf", BaseDirectory::Resource)?,
                process: Arc::clone(&mpv_process),
            };
            #[cfg(mobile)]
            let launch = engine::Launch {
                app: app.handle().clone(),
            };
            // Resuming playback at launch (gitea#353): never at session startup (`--minimized`) or after
            // a crash; desktop only.
            #[cfg(desktop)]
            let may_resume = !std::env::args().any(|a| a == tray::MINIMIZED_ARG)
                && !logs::previous_launch_crashed();
            #[cfg(mobile)]
            let may_resume = false;
            let (player, player_changes) = player::spawn(
                app.handle().clone(),
                Arc::clone(&tidal),
                store.clone(),
                launch,
                may_resume,
            );
            let player_handle = player.clone();
            app.manage(AppState {
                tidal: Arc::clone(&tidal),
                player,
                player_changes,
                store,
            });
            attach_integrations(app, &player_handle);
            // The window is created hidden (`visible: false`): shown here, except at launch at
            // startup if the notification area icon exists.
            #[cfg(desktop)]
            if tray::start_hidden(std::env::args()) {
                // The hidden window's page does not draw until it is shown (#121).
                integrations::page_visibility::sync_main(app.handle());
            } else {
                tray::show_main(app.handle());
            }
            spawn_session_watch(app.handle().clone(), tidal);
            // After `AppState`, which it reads: new releases badge (gitea#415).
            commands::feed::spawn_watch(app.handle().clone());
            #[cfg(desktop)]
            {
                // After `AppState`: the global shortcuts handler (gitea#413) takes the player from it.
                integrations::hotkeys::init(app.handle());
                integrations::hotkeys::apply(app.handle(), &ui_settings.global_shortcuts);
                commands::remote::restore(app.handle());
                updater::spawn(app.handle().clone(), Arc::clone(&mpv_process));
                app.manage(mpv_process);
            }
            #[cfg(target_os = "android")]
            apk_update::spawn(app.handle().clone());
            // Listening history with the linked computer (gitea#430), if there is one.
            handoff::history::spawn_at_launch(app.handle());
            Ok(())
        })
        .invoke_handler(commands::handler::handler())
        .build(tauri::generate_context!())
        .expect("the application failed to launch")
        .run(|_app, _event| {
            // Tauri quits without running destructors: last save of the queue (gitea#260), mpv stopped,
            // online Jam closed (#449). A postponed update ("Later") is installed at this point.
            // Quitting with the mini player open (gitea#384): its position is kept while the window
            // still exists.
            #[cfg(desktop)]
            if let RunEvent::ExitRequested { .. } = _event {
                commands::mini_player::on_exit(_app);
            }
            #[cfg(desktop)]
            if let RunEvent::Exit = _event {
                put_away(_app, &_app.state::<Arc<ProcessGuard>>());
                _app.state::<UpdateState>().install_on_exit();
            }
            // Click on the Dock icon (#371) with no window on screen: closed, minimized, or the app
            // started hidden.
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = _event
            {
                tray::show_main(_app);
            }
            #[cfg(target_os = "android")]
            android::keep_alive(_app, &_event);
        });
}

/// Before the process ends: queue and position saved at once (gitea#260), mpv stopped, and the
/// relay told that the online Jam is over (#449), which goes on meanwhile. Blocking.
#[cfg(desktop)]
pub(crate) fn put_away(app: &tauri::AppHandle, mpv: &ProcessGuard) {
    let jam = app.state::<jam::JamState>().quit();
    if let Some(state) = app.try_state::<AppState>() {
        player::flush_blocking(&state.player);
    }
    mpv.kill();
    jam.wait();
}

/// Desktop plugins and window behavior.
#[cfg(desktop)]
fn platform_builder(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    // Our own menus (#371), put in place once the language is known.
    #[cfg(target_os = "macos")]
    let builder = builder
        .enable_macos_default_menu(false)
        .on_menu_event(|app, event| integrations::menu_bar::on_event(app, &event));
    builder
        // A single instance (gitea#83): launching Seaglass again, for example while it is minimized to
        // the notification area, shows the existing window again instead of opening a second
        // player. Registered first, as the plugin asks.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if tray::show_on_second_launch(args) {
                tray::show_main(app);
            }
        }))
        // Built-in public key (gitea#489): `tauri.conf.json` has none. Without it, `updater` checks
        // nothing.
        .plugin({
            let builder = tauri_plugin_updater::Builder::new();
            match servers::updater_pubkey() {
                Some(key) => builder.pubkey(key),
                None => builder,
            }
            .build()
        })
        // Launch at startup (the user's `Run` key, current exe). Driven only by the `settings`
        // commands: no permission on the UI side. The app launched this way starts hidden in the
        // notification area (gitea#83).
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(tray::MINIMIZED_ARG)
                .build(),
        )
        .manage(UpdateState::default())
        // "Close the window" setting on "Minimize": the main window is hidden.
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. }
                if window.label() == "main" && tray::hide_on_close() =>
            {
                api.prevent_close();
                // A full screen window hidden alone would leave its empty space on screen: the whole
                // app is hidden, as with ⌘H, and macOS goes back to the desktop.
                #[cfg(target_os = "macos")]
                if window.is_fullscreen().unwrap_or(false) {
                    let _ = window.app_handle().hide();
                    return;
                }
                let _ = window.hide();
                integrations::page_visibility::sync_main(window.app_handle());
            }
            // Mini player (gitea#384): closing it brings the main window back.
            WindowEvent::CloseRequested { .. }
                if window.label() == commands::mini_player::LABEL =>
            {
                commands::mini_player::on_close_requested(window)
            }
            // Click on the notification area icon: hide if in the foreground (gitea#226).
            WindowEvent::Focused(focused) if window.label() == "main" => tray::note_focus(*focused),
            // Fullscreen (gitea#131) changes the size: the UI follows the window's actual state.
            // Minimize and restore come as a resize: the page stops drawing while minimized (#121).
            WindowEvent::Resized(_) => {
                if window.label() == "main" {
                    integrations::page_visibility::sync_main(window.app_handle());
                }
                commands::window::on_resized(window)
            }
            _ => {}
        })
}

/// Android: no notification area, no autostart, no Tauri updater (updates through
/// `apk_update`); the native Kotlin bridge instead.
#[cfg(mobile)]
fn platform_builder(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(tauri_plugin_seaglass_mobile::init())
        .manage(apk_update::UpdateState::default());
    builder
}

/// SMTC (media keys, Windows panel) and thumbnail buttons, wired to the main window, MPRIS
/// on Linux, media keys and "Now Playing" on macOS, and the notification area icon; media session
/// on Android. A failure is logged without stopping the app from starting.
fn attach_integrations(app: &tauri::App, player: &tokio::sync::mpsc::Sender<player::Cmd>) {
    let mut observers = integrations::Observers::default();
    #[cfg(desktop)]
    match tray::create(app.handle(), player.clone()) {
        Ok(handle) => observers.tray = Some(handle),
        Err(e) => tracing::warn!("notification area unavailable: {e}"),
    }
    #[cfg(desktop)]
    {
        let store = app.state::<AppState>().store.clone();
        let accounts = Arc::new(Accounts::load(store));
        commands::settings::discord::manage(app.handle(), &accounts);
        if let Some(id) = integrations::discord::client_id() {
            observers.discord = Some(integrations::discord::start(id, accounts));
        }
    }
    #[cfg(windows)]
    {
        let hwnd = app
            .get_webview_window("main")
            .ok_or_else(|| "main window not found".to_owned())
            .and_then(|w| w.hwnd().map_err(|e| e.to_string()));
        match hwnd
            .clone()
            .and_then(|h| integrations::smtc::start(h.0 as isize, player.clone()))
        {
            Ok(smtc) => observers.smtc = Some(smtc),
            Err(e) => tracing::warn!("SMTC unavailable: {e}"),
        }
        // Buttons under the thumbnail (gitea#333): `setup` runs on the window's thread.
        match hwnd
            .and_then(|h| integrations::thumbbar::start(app.handle(), h.0 as isize, player.clone()))
        {
            Ok(bar) => observers.thumbbar = Some(bar),
            Err(e) => tracing::warn!("thumbnail buttons unavailable: {e}"),
        }
    }
    #[cfg(target_os = "linux")]
    {
        observers.mpris = Some(integrations::mpris::start(
            app.handle().clone(),
            player.clone(),
        ));
    }
    #[cfg(target_os = "android")]
    {
        observers.media_session = Some(integrations::media_session::start(
            app.handle(),
            player.clone(),
        ));
    }
    #[cfg(target_os = "macos")]
    {
        observers.media_center = Some(integrations::media_center::start(
            app.handle().clone(),
            player,
        ));
        integrations::notify::listen(app.handle());
    }
    if player
        .try_send(player::Cmd::AttachObservers(Box::new(observers)))
        .is_err()
    {
        tracing::warn!("integrations not attached: player unavailable");
    }
}

/// SQLite database in the app's data folder; the app works without it, with no persistence.
fn open_store(app: &tauri::App) -> Option<Arc<Store>> {
    let open = || -> anyhow::Result<Store> {
        let dir = app.path().app_data_dir()?;
        std::fs::create_dir_all(&dir)?;
        Ok(Store::open(&dir.join(DB_FILE))?)
    };
    match open() {
        Ok(store) => Some(Arc::new(store)),
        Err(e) => {
            tracing::error!("SQLite database unavailable, no persistence: {e}");
            None
        }
    }
}

/// Event sent when TIDAL refuses the refresh along the way (gitea#259): the UI goes back to the
/// sign-in screen.
const SESSION_LOST_EVENT: &str = "session-lost";

fn spawn_session_watch(app: tauri::AppHandle, tidal: Arc<TidalClient>) {
    use tauri::Emitter;
    tauri::async_runtime::spawn(async move {
        loop {
            tidal.session_lost().await;
            if let Err(e) = app.emit(SESSION_LOST_EVENT, ()) {
                tracing::warn!("cannot emit {SESSION_LOST_EVENT}: {e}");
            }
        }
    });
}
