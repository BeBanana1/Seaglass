//! Tells the main window's WebView when nobody can see it (#121), so that the page stops drawing.
//!
//! On Windows, neither `window.hide()` (notification area, mini player) nor a minimize reaches the
//! WebView2 controller: tauri-runtime-wry only hides the window, and wry's `WM_SIZE` handler skips
//! `SIZE_MINIMIZED`. The page then keeps `document.hidden == false` and runs its frame loop and CSS
//! animations for nothing (~60-70 % of one core during playback, `docs/system.md`, "Performance
//! measurements"). Setting the controller's `IsVisible` makes Chromium fire `visibilitychange`,
//! stop `requestAnimationFrame` and animations, and drop its tiles; the UI's `followPosition`
//! already stops on that event. A covered (not minimized) window stays visible here.
//!
//! Elsewhere (Linux), a no-op: WebKitGTK follows the widget's own visibility.

use tauri::{AppHandle, Manager, WebviewWindow};

/// Is the page worth drawing? Pure logic, tested.
fn page_visible(shown: bool, minimized: bool) -> bool {
    shown && !minimized
}

/// Brings the WebView's visibility in line with the main window's state. Called after every
/// show / hide of the main window and on its `Resized` events (minimize and restore send one).
pub fn sync(window: &WebviewWindow) {
    let visible = page_visible(
        window.is_visible().unwrap_or(true),
        window.is_minimized().unwrap_or(false),
    );
    apply(window, visible);
}

/// Same, from a window event (`Window`, not `WebviewWindow`) or the app's setup.
pub fn sync_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        sync(&window);
    }
}

#[cfg(windows)]
fn apply(window: &WebviewWindow, visible: bool) {
    use std::sync::atomic::{AtomicU8, Ordering};

    /// Last state sent: 0 = none yet, 1 = hidden, 2 = visible. `Resized` comes on every step of a
    /// drag: the WebView is only told when the state changes.
    static LAST: AtomicU8 = AtomicU8::new(0);

    let state = if visible { 2 } else { 1 };
    // Compared on the WebView's thread, where the calls come one after the other (#538): compared
    // here, two callers could leave `LAST` on one state and the WebView on the other.
    let sent = window.with_webview(move |webview| {
        if LAST.load(Ordering::Relaxed) == state {
            return;
        }
        // SAFETY: COM call on the controller wry created, run by `with_webview` on the thread
        // that owns it.
        match unsafe { webview.controller().SetIsVisible(visible) } {
            Ok(()) => LAST.store(state, Ordering::Relaxed),
            // `LAST` stays as it was: the next call tries again.
            Err(e) => tracing::warn!("WebView visibility not changed: {e}"),
        }
    });
    if let Err(e) = sent {
        tracing::warn!("WebView visibility not changed: {e}");
    }
}

#[cfg(not(windows))]
fn apply(_window: &WebviewWindow, _visible: bool) {}

#[cfg(test)]
mod tests {
    use super::page_visible;

    #[test]
    fn drawn_only_when_shown_and_not_minimized() {
        assert!(page_visible(true, false));
        assert!(!page_visible(true, true));
        assert!(!page_visible(false, false));
        assert!(!page_visible(false, true));
    }
}
