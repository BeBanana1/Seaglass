//! Android Auto (#204, #549): the library the car browses, search, and what it plays.
//!
//! The Kotlin service (`PlaybackService.kt`, a Media3 `MediaLibraryService`) only translates:
//! each request of the car comes here through the session's actions (`browse`, `carPlay`,
//! `carSearch`, `carPlaySearch`), and the answer goes back through `Bridge` (`browseResult`,
//! `carPlayResult`, `carSearchResult`, `carLibraryChanged`).
//!
//! The tree has three root tabs (Pins, Mixes, Recently played). Browsing opens pins, mixes,
//! albums, playlists, and artists; playable entries play their whole list (preceded by "Shuffle"
//! when non-empty). A pin's tracks are read by the same commands as its page, in the list's
//! default order (playlist position, newest liked tracks first): the sort remembered on the phone
//! needs the UI's collation.
//!
//! Media ids are built and parsed in `tree.rs` only; they come back from outside, so a played
//! pin id is only accepted for a pin of the settings and a track of its list. A short-lived
//! cache of recently browsed lists avoids fetching the whole list again when the user taps a
//! track.
//!
//! - `tree.rs`: the pure tree (ids, items, play arguments, list cache, typed errors), tested on
//!   the desktop.
//! - `android.rs`: the glue (reading the lists, searching, playing, answering the car), compiled
//!   on Android only. The module itself is compiled on Android and in tests only.
//!
//! Who may use the library at all is decided on the Kotlin side (`CarCallers.kt`, #245).

mod tree;

#[cfg(target_os = "android")]
mod android;

#[cfg(target_os = "android")]
pub use android::{browse, notify_changed, play, play_search, search};
