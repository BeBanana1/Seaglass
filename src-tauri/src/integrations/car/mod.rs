//! Android Auto (#204): the library the car browses, and what it plays.
//!
//! The Kotlin service (`PlaybackService.kt`, a Media3 `MediaLibraryService`) only translates:
//! each request of the car comes here through the session's actions (`browse`, `carPlay`),
//! and the answer goes back through `Bridge` (`browseResult`, `carPlayResult`,
//! `carLibraryChanged`). The tree is root → "Pins" tab → a pin → its tracks, preceded by a
//! "Shuffle" entry when the pin is not empty. A pin's tracks are read by the same commands as
//! its page, in the list's default order (playlist position, newest liked tracks first): the
//! sort remembered on the phone needs the UI's collation.
//!
//! Media ids are built and parsed in `tree.rs` only; they come back from outside, so a played id
//! is only accepted for a pin of the settings and a track of its list. A short-lived cache of
//! recently browsed pins avoids fetching the whole list again when the user taps a track.
//!
//! - `tree.rs`: the pure tree (ids, items, play arguments, pin cache, typed errors), tested on
//!   the desktop.
//! - `android.rs`: the glue (reading the pins and their tracks, playing, answering the car),
//!   compiled on Android only. The module itself is compiled on Android and in tests only.
//!
//! Who may use the library at all is decided on the Kotlin side (`CarCallers.kt`, GitHub #245).

mod tree;

#[cfg(target_os = "android")]
mod android;

#[cfg(target_os = "android")]
pub use android::{browse, notify_changed, play};
