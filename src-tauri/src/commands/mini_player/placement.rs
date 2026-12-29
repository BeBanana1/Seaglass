//! Where the mini player's window goes on the screens, and which way its lyrics open (#477). Pure
//! logic, tested. Positions are in physical pixels, sizes in logical ones.
//!
//! The controls are the fixed point: the lyrics are added under or over them, and the position that
//! is kept is theirs, whatever the window's.

use serde::Serialize;
use tauri::{Monitor, PhysicalPosition, PhysicalSize};

/// Logical size of the controls, the whole window while the lyrics are closed: the mini player's
/// UI is drawn for it (`MiniWindow.svelte`).
pub(super) const WIDTH: f64 = 360.0;
const CONTROLS: f64 = 112.0;
/// Lyrics area: three rows of text.
const LYRICS: f64 = 84.0;
/// Gap from the screen's bottom right corner on first open (above the
/// taskbar).
const MARGIN_X: f64 = 24.0;
const MARGIN_Y: f64 = 72.0;
/// Top strip of the controls that must stay on a screen so that they can be grabbed.
const GRIP: i32 = 40;

/// Side of the controls on which the lyrics are open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum LyricsSide {
    Below,
    Above,
}

/// Rectangle of a screen in physical pixels.
#[derive(Debug, Clone, Copy)]
pub(super) struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Area {
    /// The whole screen.
    pub(super) fn of(monitor: &Monitor) -> Self {
        Self::new(*monitor.position(), *monitor.size())
    }

    /// The screen without the taskbar, the Dock or the panels.
    pub(super) fn usable(monitor: &Monitor) -> Self {
        let area = monitor.work_area();
        Self::new(area.position, area.size)
    }

    fn new(p: PhysicalPosition<i32>, s: PhysicalSize<u32>) -> Self {
        Self {
            x: p.x,
            y: p.y,
            w: i32::try_from(s.width).unwrap_or(i32::MAX),
            h: i32::try_from(s.height).unwrap_or(i32::MAX),
        }
    }

    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Index of the screen that holds the top of the controls. None: an unplugged screen, or a
/// minimized window (-32000 on Windows), they would be out of view.
pub(super) fn screen_of(controls: (i32, i32), screens: &[Area]) -> Option<usize> {
    let (x, y) = (
        controls.0.saturating_add(GRIP),
        controls.1.saturating_add(GRIP / 2),
    );
    screens.iter().position(|s| s.contains(x, y))
}

/// Bottom right corner of the screen, for the controls.
pub(super) fn corner(screen: Area, scale: f64) -> (i32, i32) {
    let w = physical(WIDTH + MARGIN_X, scale);
    let h = physical(CONTROLS + MARGIN_Y, scale);
    (screen.x + screen.w - w, screen.y + screen.h - h)
}

/// Height of the window, in logical pixels.
pub(super) fn height(lyrics: Option<LyricsSide>) -> f64 {
    match lyrics {
        Some(_) => CONTROLS + LYRICS,
        None => CONTROLS,
    }
}

/// Below the controls when the lyrics fit there in the usable part of the screen, otherwise above
/// them. A screen too small for either: below, the controls stay at the top of the window.
pub(super) fn side(controls_y: i32, usable: Area, scale: f64) -> LyricsSide {
    let bottom = controls_y.saturating_add(physical(CONTROLS + LYRICS, scale));
    let top = controls_y.saturating_sub(offset(Some(LyricsSide::Above), scale));
    if bottom > usable.y + usable.h && top >= usable.y {
        LyricsSide::Above
    } else {
        LyricsSide::Below
    }
}

/// From the top of the window down to the controls, in physical pixels: what the window grew by if
/// the lyrics are above. Difference of two rounded heights, as the system rounds each of them.
pub(super) fn offset(lyrics: Option<LyricsSide>, scale: f64) -> i32 {
    match lyrics {
        Some(LyricsSide::Above) => physical(CONTROLS + LYRICS, scale) - physical(CONTROLS, scale),
        _ => 0,
    }
}

fn physical(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

/// Does GTK draw on Wayland? An app does not choose its position there, so a window can only grow
/// downwards. GTK takes the first backend of `GDK_BACKEND` that opens, `*` (the default) trying
/// Wayland before X11. `compositor`: there is one to open; X11 is assumed to be there.
#[cfg(any(target_os = "linux", test))]
pub(super) fn on_wayland(gdk_backend: Option<&str>, compositor: bool) -> bool {
    let first = gdk_backend
        .unwrap_or("*")
        .split(',')
        .find(|name| matches!(*name, "wayland" | "x11" | "*"));
    compositor && first != Some("x11")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Area = Area {
        x: -1920,
        y: 0,
        w: 1920,
        h: 1080,
    };
    const MAIN: Area = Area {
        x: 0,
        y: 0,
        w: 2560,
        h: 1440,
    };
    /// `MAIN` without a 48 px taskbar.
    const USABLE: Area = Area { h: 1392, ..MAIN };

    #[test]
    fn saved_position_must_stay_on_a_screen() {
        assert_eq!(screen_of((100, 100), &[MAIN]), Some(0));
        assert_eq!(screen_of((-1000, 500), &[LEFT, MAIN]), Some(0));
        assert_eq!(screen_of((100, 500), &[LEFT, MAIN]), Some(1));
        // Left screen unplugged: the window would be out of view.
        assert_eq!(screen_of((-1000, 500), &[MAIN]), None);
        // Window minimized on Windows.
        assert_eq!(screen_of((-32000, -32000), &[LEFT, MAIN]), None);
        // Only a bit of the right edge shows: too little to grab.
        assert_eq!(screen_of((2550, 100), &[MAIN]), None);
        assert_eq!(screen_of((i32::MAX, i32::MAX), &[MAIN]), None);
    }

    #[test]
    fn first_opening_goes_to_the_bottom_right_corner() {
        assert_eq!(corner(MAIN, 1.0), (2560 - 384, 1440 - 184));
        assert_eq!(corner(MAIN, 1.5), (2560 - 576, 1440 - 276));
        assert_eq!(corner(LEFT, 1.0), (-1920 + 1920 - 384, 1080 - 184));
    }

    #[test]
    fn lyrics_open_below_unless_the_taskbar_is_in_the_way() {
        assert_eq!(side(100, USABLE, 1.0), LyricsSide::Below);
        // Exactly enough room, then one pixel too few.
        assert_eq!(side(1392 - 196, USABLE, 1.0), LyricsSide::Below);
        assert_eq!(side(1392 - 195, USABLE, 1.0), LyricsSide::Above);
        // The default corner, at any scale.
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (_, y) = corner(MAIN, scale);
            assert_eq!(side(y, USABLE, scale), LyricsSide::Above, "at {scale}");
        }
        // The same place has room or not depending on the scale.
        assert_eq!(side(1150, USABLE, 1.0), LyricsSide::Below);
        assert_eq!(side(1150, USABLE, 1.5), LyricsSide::Above);
    }

    #[test]
    fn lyrics_open_below_when_they_fit_nowhere() {
        let short = Area { h: 150, ..MAIN };
        assert_eq!(side(10, short, 1.0), LyricsSide::Below);
        // Same on a screen that does not start at 0.
        let lower = Area {
            y: 1440,
            h: 150,
            ..MAIN
        };
        assert_eq!(side(1450, lower, 1.0), LyricsSide::Below);
        assert_eq!(side(i32::MAX, MAIN, 1.0), LyricsSide::Above);
        assert_eq!(side(i32::MIN, MAIN, 1.0), LyricsSide::Below);
    }

    #[test]
    fn only_lyrics_above_shift_the_controls_in_the_window() {
        assert_eq!(offset(None, 1.5), 0);
        assert_eq!(offset(Some(LyricsSide::Below), 1.5), 0);
        assert_eq!(offset(Some(LyricsSide::Above), 1.0), 84);
        assert_eq!(offset(Some(LyricsSide::Above), 1.5), 126);
        // 123.2 → 123 and 215.6 → 216: one more than 92.4 rounded on its own.
        assert_eq!(offset(Some(LyricsSide::Above), 1.1), 93);
    }

    #[test]
    fn wayland_is_the_default_of_gtk_when_present() {
        for backends in [None, Some("*"), Some("wayland"), Some("wayland,x11")] {
            assert!(on_wayland(backends, true), "{backends:?}");
            // An X11 session: GTK falls back to it.
            assert!(!on_wayland(backends, false), "{backends:?}");
        }
        // X11 asked for, through XWayland.
        assert!(!on_wayland(Some("x11"), true));
        assert!(!on_wayland(Some("x11,wayland"), true));
        assert!(!on_wayland(Some("x11,*"), true));
        // Not a backend of this GTK: skipped.
        assert!(on_wayland(Some("mir,wayland"), true));
    }
}
