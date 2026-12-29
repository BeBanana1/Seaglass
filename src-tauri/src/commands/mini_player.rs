//! Desktop mini player (gitea#384): a small borderless window, optionally always on top,
//! that replaces the main window while it is open. It loads the same UI, which recognizes
//! itself by its window label and only displays `player-state` and sends the player
//! commands. The position, "always on top" and the lyrics area are kept in the SQLite
//! settings, read and written off the async workers and the main thread (#269).
//!
//! The lyrics (#477) make the window taller, on the side where there is room (`placement.rs`): the
//! controls stay where they are on the screen, and their position is the one kept.
//!
//! Closing the mini player (its button, Alt+F4) shows the main window again; showing the
//! main window again (notification area, relaunching the app) closes the mini player
//! (`tray::show_main`). The two are never visible together.

mod placement;

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, LogicalUnit, Manager, PhysicalPosition, PixelUnit, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowSizeConstraints,
};
use tokio::sync::oneshot;

pub use placement::LyricsSide;
use placement::{Area, WIDTH, corner, height, offset, screen_of, side};

use super::{AppState, CmdResult, err};
use crate::integrations::tray;

/// Window label, used by `capabilities/mini.json` and the UI.
pub const LABEL: &str = "mini";
const KEY: &str = "mini_player";
/// Side of the lyrics, sent to the page.
const LYRICS_EVENT: &str = "mini-player-lyrics";
/// GTK ignores the size given to a window that is not resizable, and opens it 200 px tall (#477).
/// There, the window is resizable between two equal limits, on X11 and on Wayland.
const HELD_BY_LIMITS: bool = cfg!(target_os = "linux");

/// Serializes the read-modify-save of the prefs: the position and "always on top" are saved
/// from different threads (#269).
static PREFS: Mutex<()> = Mutex::new(());

/// Lyrics open in the window, `None` while they are closed.
static LYRICS: Mutex<Option<LyricsSide>> = Mutex::new(None);

fn lyrics() -> MutexGuard<'static, Option<LyricsSide>> {
    LYRICS.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct MiniPrefs {
    on_top: bool,
    /// Lyrics area open (#477).
    lyrics: bool,
    /// Top left corner of the controls in physical pixels, `None` before the first close.
    position: Option<(i32, i32)>,
}

impl Default for MiniPrefs {
    fn default() -> Self {
        // Always on top by default: that is the expected use of a mini player.
        Self {
            on_top: true,
            lyrics: false,
            position: None,
        }
    }
}

fn load(app: &AppHandle) -> MiniPrefs {
    app.try_state::<AppState>()
        .and_then(|state| state.store.clone())
        .and_then(|store| store.get_setting(KEY).ok().flatten())
        .unwrap_or_default()
}

/// `load` in a blocking task.
async fn read(app: &AppHandle) -> MiniPrefs {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || load(&app))
        .await
        .unwrap_or_default()
}

/// Changes the saved prefs; blocking (SQLite).
fn update(app: &AppHandle, change: impl FnOnce(&mut MiniPrefs)) {
    let _guard = PREFS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut prefs = load(app);
    let before = prefs;
    change(&mut prefs);
    if prefs != before {
        save(app, &prefs);
    }
}

fn save(app: &AppHandle, prefs: &MiniPrefs) {
    let Some(store) = app
        .try_state::<AppState>()
        .and_then(|state| state.store.clone())
    else {
        return;
    };
    if let Err(e) = store.set_setting(KEY, prefs) {
        tracing::warn!("mini player settings not saved: {e}");
    }
}

/// Position of the controls on open, and the scale of their screen: the kept one if it is still
/// on a screen, otherwise the bottom right corner of the main window's screen.
fn place(app: &AppHandle, saved: Option<(i32, i32)>) -> Option<((i32, i32), f64)> {
    let monitors = app.available_monitors().ok()?;
    let screens: Vec<Area> = monitors.iter().map(Area::of).collect();
    if let Some((pos, i)) = saved.and_then(|p| Some((p, screen_of(p, &screens)?))) {
        return Some((pos, monitors[i].scale_factor()));
    }
    let monitor = app
        .get_webview_window("main")
        .and_then(|main| main.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    Some((corner(Area::of(&monitor), scale), scale))
}

/// Side on which the lyrics open around controls at this position.
fn side_at(app: &AppHandle, controls: (i32, i32), scale: f64) -> LyricsSide {
    if grows_downwards_only() {
        return LyricsSide::Below;
    }
    let monitors = app.available_monitors().unwrap_or_default();
    let screens: Vec<Area> = monitors.iter().map(Area::of).collect();
    screen_of(controls, &screens).map_or(LyricsSide::Below, |i| {
        side(controls.1, Area::usable(&monitors[i]), scale)
    })
}

#[cfg(target_os = "linux")]
fn grows_downwards_only() -> bool {
    let backends = std::env::var("GDK_BACKEND").ok();
    placement::on_wayland(backends.as_deref(), compositor_answers())
}

/// Is there a Wayland compositor where GTK looks for one? `WAYLAND_DISPLAY` alone does not tell:
/// without it, libwayland still tries `wayland-0`.
#[cfg(target_os = "linux")]
fn compositor_answers() -> bool {
    use std::{env::var_os, os::unix::net::UnixStream, path::Path};

    let name = var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into());
    var_os("XDG_RUNTIME_DIR")
        .is_some_and(|dir| UnixStream::connect(Path::new(&dir).join(name)).is_ok())
}

#[cfg(not(target_os = "linux"))]
fn grows_downwards_only() -> bool {
    false
}

/// The same minimum and maximum: see `HELD_BY_LIMITS`.
fn limits(height: f64) -> WindowSizeConstraints {
    let px = |v| Some(PixelUnit::Logical(LogicalUnit::new(v)));
    WindowSizeConstraints {
        min_width: px(WIDTH),
        max_width: px(WIDTH),
        min_height: px(height),
        max_height: px(height),
    }
}

/// Opens the mini player (or brings it to the front) and hides the main window. Call it
/// off the main thread (`async` command, task): creating a WebView from an event
/// handler blocks on Windows.
async fn open(app: &AppHandle) -> tauri::Result<()> {
    tray::unhide_app(app);
    if let Some(mini) = app.get_webview_window(LABEL) {
        mini.unminimize()?;
        mini.show()?;
        mini.set_focus()?;
    } else {
        let prefs = read(app).await;
        let placed = place(app, prefs.position);
        let open = prefs.lyrics.then(|| {
            placed.map_or(LyricsSide::Below, |(controls, scale)| {
                side_at(app, controls, scale)
            })
        });
        // Before the window: its page asks for it as soon as it loads.
        *lyrics() = open;
        let mut mini = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
            .title("Seaglass")
            .inner_size(WIDTH, height(open))
            .resizable(HELD_BY_LIMITS)
            .maximizable(false)
            .decorations(false)
            .always_on_top(prefs.on_top)
            .visible(false);
        if HELD_BY_LIMITS {
            mini = mini.inner_size_constraints(limits(height(open)));
        }
        let mini = mini.build()?;
        if let Some(((x, y), scale)) = placed {
            mini.set_position(PhysicalPosition::new(x, y - offset(open, scale)))?;
        }
        mini.show()?;
        mini.set_focus()?;
    }
    if let Some(main) = app.get_webview_window("main") {
        main.hide()?;
        crate::integrations::page_visibility::sync(&main);
    }
    Ok(())
}

/// Opens or closes the lyrics around the controls, which do not move on the screen. On the main
/// thread, so that nothing comes between the size and the position.
fn show_lyrics(mini: &WebviewWindow, open: bool) -> tauri::Result<()> {
    // Never locked for longer than a read or a write: changing the window sends it messages on this
    // same thread, and their handlers may need the side too.
    if lyrics().is_some() == open {
        return Ok(());
    }
    let scale = mini.scale_factor()?;
    let (x, y) = controls_now(&mini.as_ref().window())?;
    let next = open.then(|| side_at(mini.app_handle(), (x, y), scale));
    // The page first: it attaches the controls to the edge that stays, so that they do not jump
    // when the window changes.
    mini.emit_to(LABEL, LYRICS_EVENT, next)?;
    // What the page now shows, even if the window did not follow: the button must still work.
    *lyrics() = next;
    let size = LogicalSize::new(WIDTH, height(next));
    reshape(mini, (x, y - offset(next, scale)), size)
}

/// One `SetWindowPos` for both: with `set_size` then `set_position`, closing the lyrics above showed
/// the smaller window at its former place for a frame.
#[cfg(windows)]
fn reshape(mini: &WebviewWindow, (x, y): (i32, i32), size: LogicalSize<f64>) -> tauri::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
    };

    let size = size.to_physical::<i32>(mini.scale_factor()?);
    // The shadow of a window without decorations counts in its outer size.
    let (outer, inner) = (
        mini.outer_size()?.cast::<i32>(),
        mini.inner_size()?.cast::<i32>(),
    );
    let w = size.width + outer.width - inner.width;
    let h = size.height + outer.height - inner.height;
    let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER;
    // SAFETY: plain call on the window's own thread, with the handle Tauri just gave.
    unsafe { SetWindowPos(mini.hwnd()?, None, x, y, w, h, flags) }
        .map_err(|e| tauri::Error::Io(e.into()))
}

#[cfg(not(windows))]
fn reshape(mini: &WebviewWindow, (x, y): (i32, i32), size: LogicalSize<f64>) -> tauri::Result<()> {
    let to = PhysicalPosition::new(x, y);
    if HELD_BY_LIMITS {
        mini.set_size_constraints(limits(size.height))?;
    }
    mini.set_size(size)?;
    // Always, and after the size: macOS keeps the bottom left corner of the window.
    mini.set_position(to)
}

/// Position of the window, as `set_position` takes it. Linux: that of its content, the same without
/// decorations; the outer one counts a frame that the window manager may report all the same (WSLg).
fn position(mini: &tauri::Window) -> tauri::Result<PhysicalPosition<i32>> {
    if cfg!(target_os = "linux") {
        mini.inner_position()
    } else {
        mini.outer_position()
    }
}

/// Where the controls are on the screen now. On the main thread, where the window and the side of
/// its lyrics change together.
fn controls_now(mini: &tauri::Window) -> tauri::Result<(i32, i32)> {
    Ok(controls(position(mini)?, *lyrics(), mini.scale_factor()?))
}

/// Top left corner of the controls in a window at this position.
fn controls(window: PhysicalPosition<i32>, lyrics: Option<LyricsSide>, scale: f64) -> (i32, i32) {
    (window.x, window.y + offset(lyrics, scale))
}

/// Opening from the notification area menu, which runs on the main thread.
pub fn open_in_background(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = open(&app).await {
            tracing::warn!("mini player not opened: {e}");
        }
    });
}

/// The mini player closes (its button, Alt+F4, main window shown again): its
/// position is kept, off the main thread, and the main window comes back. Only the saving waits: by
/// then the mini player may be open again, with its lyrics on the other side.
pub(crate) fn on_close_requested(window: &tauri::Window) {
    let app = window.app_handle();
    if let Ok(controls) = controls_now(window) {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || remember_position(&app, controls));
    }
    tray::reveal_main(app);
}

/// The app quits (notification area menu) with the mini player open: its
/// position is kept, since its closing does not go through `CloseRequested`. Right away: the
/// process ends after this.
pub(crate) fn on_exit(app: &AppHandle) {
    if let Some(mini) = app.get_webview_window(LABEL)
        && let Ok(controls) = controls_now(&mini.as_ref().window())
    {
        remember_position(app, controls);
    }
}

fn remember_position(app: &AppHandle, controls: (i32, i32)) {
    update(app, |prefs| prefs.position = Some(controls));
}

#[tauri::command]
pub async fn open_mini_player(app: AppHandle) -> CmdResult<()> {
    open(&app).await.map_err(err)
}

/// Back to the main window; closing the mini player shows it again.
#[tauri::command]
pub async fn close_mini_player(app: AppHandle) -> CmdResult<()> {
    tray::show_main(&app);
    Ok(())
}

#[tauri::command]
pub async fn mini_player_on_top(app: AppHandle) -> CmdResult<bool> {
    Ok(read(&app).await.on_top)
}

/// Sets "Always on top" and returns the state kept.
#[tauri::command]
pub async fn set_mini_player_on_top(app: AppHandle, on_top: bool) -> CmdResult<bool> {
    if let Some(mini) = app.get_webview_window(LABEL) {
        mini.set_always_on_top(on_top).map_err(err)?;
    }
    tauri::async_runtime::spawn_blocking(move || update(&app, |prefs| prefs.on_top = on_top))
        .await
        .map_err(err)?;
    Ok(on_top)
}

/// Lyrics area of the window: its side, `null` while closed.
#[tauri::command]
pub async fn mini_player_lyrics() -> CmdResult<Option<LyricsSide>> {
    Ok(*lyrics())
}

/// Opens or closes the lyrics area; its side comes back through `mini-player-lyrics`. What is saved
/// is the state of the window at that time, not `open`: two quick clicks are shown in order, but
/// their savings may run in any order.
#[tauri::command]
pub async fn set_mini_player_lyrics(app: AppHandle, open: bool) -> CmdResult<()> {
    // Sent by this window only: closed since, there is nothing to change.
    let Some(mini) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    let (shown, wait) = oneshot::channel();
    let window = mini.clone();
    mini.run_on_main_thread(move || {
        if let Err(e) = show_lyrics(&window, open) {
            tracing::warn!("mini player lyrics not shown: {e}");
        }
        let _ = shown.send(());
    })
    .map_err(err)?;
    // An error: the app quits, without running it.
    if wait.await.is_err() {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || {
        update(&app, |prefs| prefs.lyrics = lyrics().is_some());
    })
    .await
    .map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_kept_is_that_of_the_controls() {
        let window = PhysicalPosition::new(300, 500);
        assert_eq!(controls(window, None, 1.5), (300, 500));
        assert_eq!(controls(window, Some(LyricsSide::Below), 1.5), (300, 500));
        assert_eq!(controls(window, Some(LyricsSide::Above), 1.5), (300, 626));
    }

    #[test]
    fn prefs_default_to_on_top_and_survive_missing_fields() {
        let prefs: MiniPrefs = serde_json::from_str("{}").unwrap();
        assert_eq!(prefs, MiniPrefs::default());
        assert!(prefs.on_top && !prefs.lyrics);
        let prefs: MiniPrefs =
            serde_json::from_str(r#"{"onTop":false,"position":[10,20]}"#).unwrap();
        assert_eq!(
            prefs,
            MiniPrefs {
                on_top: false,
                lyrics: false,
                position: Some((10, 20))
            }
        );
    }
}
