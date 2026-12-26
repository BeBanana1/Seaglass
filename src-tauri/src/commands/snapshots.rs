//! Copies of the lists kept from one launch to the next (gitea#181): playlist pages and library
//! tabs. The UI displays the copy at once, then the up to date version: a
//! playlist is revalidated by its ETag (gitea#152), the liked tracks too for a day (#309), and
//! the other library tabs, much shorter, are always read again in full. The home is kept too: the
//! app opens on it before its session is restored (#310).
//!
//! Writes and reads on a blocking thread (`spawn_blocking`): the database is shared
//! with the queue saving. Writes are not awaited; two writes
//! of the same key can therefore swap, which at worst leaves a slightly
//! old copy, replaced at the next opening. A list asked before a sign-in or a sign-out is never
//! written after it (`Asked`, #349).

use std::collections::HashMap;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::catalog::check_playlist_uuid;
use super::{AppState, CmdResult, err};
use crate::content::filtered;
use crate::store::{SnapshotLimit, Store};
use crate::tidal::LIBRARY_MAX;
use crate::tidal::home::HomeRead;
use crate::tidal::models::{
    AlbumSummary, ArtistSummary, HomeRow, LibraryList, PlaylistPage, PlaylistSummary, TrackEntry,
};

/// As in memory (`tidal/playlist.rs`): 20 playlists, 20,000 tracks at most.
const PLAYLISTS: SnapshotLimit = SnapshotLimit {
    prefix: "playlist:",
    count: 20,
    size: 20_000,
};

/// Library tabs kept. Mixes are not among them: their images are signed URLs
/// that expire, and their content changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryTab {
    Tracks,
    Albums,
    Artists,
    Playlists,
}

const LIBRARY: &str = "library:";

impl LibraryTab {
    fn key(self) -> &'static str {
        match self {
            Self::Tracks => "library:tracks",
            Self::Albums => "library:albums",
            Self::Artists => "library:artists",
            Self::Playlists => "library:playlists",
        }
    }
}

/// Copy of a tab, serialized like the tab command's response.
#[derive(Serialize)]
#[serde(untagged)]
pub enum CachedLibrary {
    Tracks(LibraryList<TrackEntry>),
    Albums(LibraryList<AlbumSummary>),
    Artists(LibraryList<ArtistSummary>),
    Playlists(LibraryList<PlaylistSummary>),
}

/// Number of items of a tab, `truncated` if its list stopped at the cap (gitea#91).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct TabCount {
    pub count: usize,
    pub truncated: bool,
}

/// Sizes of the tabs' copies, `None` without a copy.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct LibraryCounts {
    pub tracks: Option<TabCount>,
    pub albums: Option<TabCount>,
    pub artists: Option<TabCount>,
    pub playlists: Option<TabCount>,
}

impl LibraryCounts {
    fn new(sizes: &HashMap<String, usize>) -> Self {
        let count = |tab: LibraryTab| {
            sizes.get(tab.key()).map(|&count| TabCount {
                count,
                truncated: count >= LIBRARY_MAX,
            })
        };
        Self {
            tracks: count(LibraryTab::Tracks),
            albums: count(LibraryTab::Albums),
            artists: count(LibraryTab::Artists),
            playlists: count(LibraryTab::Playlists),
        }
    }
}

const HOME: &str = "home";

/// State of the copies when a list was asked for, to take before the request: `save` writes
/// nothing if they were cleared meanwhile (another account, #349).
#[derive(Debug, Clone, Copy)]
pub(super) struct Asked(Option<u64>);

impl Asked {
    pub(super) fn now(state: &AppState) -> Self {
        Self(state.store.as_ref().map(|s| s.snapshot_generation()))
    }
}

/// Home as TIDAL gave it: the local row, the content filter and the layout, which may change
/// meanwhile, are applied when it is read back.
#[derive(Serialize, Deserialize)]
struct HomeCopy {
    /// Account it was read for; absent from the copies made before #349.
    #[serde(default)]
    user: Option<u64>,
    /// The titles are in this language.
    locale: String,
    rows: Vec<HomeRow>,
}

impl HomeCopy {
    fn new(home: &HomeRead) -> Self {
        let mut rows = home.rows.clone();
        for row in &mut rows {
            // Its card opens the personal link, only known once the home is read again (#129).
            row.rewind = None;
        }
        Self {
            user: Some(home.user),
            locale: home.locale.to_owned(),
            rows,
        }
    }

    /// `user`: the account signed in, if it is known yet (not at launch, #310).
    fn rows(self, locale: &str, user: Option<u64>) -> Option<Vec<HomeRow>> {
        let same_user = user.is_none() || self.user.is_none() || self.user == user;
        (same_user && self.locale == locale && !self.rows.is_empty()).then_some(self.rows)
    }
}

/// Keeps the home once read in full, unless its account signed out meanwhile.
pub(super) async fn save_home(state: &AppState, home: &HomeRead, asked: Asked) {
    let user = state.tidal.session().await.map(|s| s.user_id);
    if home.complete && user == Some(home.user) {
        let copy = HomeCopy::new(home);
        save(state, HOME.to_owned(), copy, home.rows.len(), None, asked);
    }
}

pub(super) async fn load_home(state: &AppState) -> Option<Vec<HomeRow>> {
    let copy: HomeCopy = load(state.store.clone(), HOME.to_owned()).await?;
    let user = state.tidal.session().await.map(|s| s.user_id);
    copy.rows(crate::i18n::tidal_locale(), user)
}

fn playlist_key(uuid: &str) -> String {
    format!("{}{uuid}", PLAYLISTS.prefix)
}

/// Copy of the playlist: in memory, otherwise on disk (then kept in memory).
#[tauri::command]
pub async fn cached_playlist(
    state: State<'_, AppState>,
    uuid: String,
) -> CmdResult<Option<PlaylistPage>> {
    check_playlist_uuid(&uuid)?;
    if let Some(page) = state.tidal.cached_playlist(&uuid) {
        return Ok(Some(filtered(page)));
    }
    let since = state.tidal.account_mark();
    let page: Option<PlaylistPage> = load(state.store.clone(), playlist_key(&uuid)).await;
    if let Some(page) = &page {
        state
            .tidal
            .restore_playlist(&uuid, page.clone(), since)
            .await;
    }
    Ok(filtered(page))
}

/// Copy of the tab recorded at the last full load, `None` without a copy.
#[tauri::command]
pub async fn cached_library(
    state: State<'_, AppState>,
    tab: LibraryTab,
) -> CmdResult<Option<CachedLibrary>> {
    let store = state.store.clone();
    let key = tab.key().to_owned();
    Ok(match tab {
        LibraryTab::Tracks => load::<LibraryList<TrackEntry>>(store, key)
            .await
            .map(|list| {
                // Playback may start from the copy before the re-read: tracks in the cache.
                state
                    .tidal
                    .cache
                    .insert_all(list.items.iter().map(|e| &e.track));
                CachedLibrary::Tracks(list)
            }),
        LibraryTab::Albums => load(store, key).await.map(CachedLibrary::Albums),
        LibraryTab::Artists => load(store, key).await.map(CachedLibrary::Artists),
        LibraryTab::Playlists => load(store, key).await.map(CachedLibrary::Playlists),
    })
}

/// Number of items of each tab before it is opened (#328): the lists themselves, up to a few MB,
/// are not read.
#[tauri::command]
pub async fn library_counts(state: State<'_, AppState>) -> CmdResult<LibraryCounts> {
    let Some(store) = state.store.clone() else {
        return Ok(LibraryCounts::default());
    };
    let sizes = tauri::async_runtime::spawn_blocking(move || store.snapshot_sizes(LIBRARY))
        .await
        .map_err(err)?
        .map_err(err)?;
    Ok(LibraryCounts::new(&sizes))
}

/// Page read in full: kept if it has a revision (without one, nothing would say whether it
/// is still right).
pub(super) fn save_playlist(state: &AppState, page: &PlaylistPage, asked: Asked) {
    if page.revision.is_none() {
        return;
    }
    let key = playlist_key(&page.playlist.uuid);
    save(
        state,
        key,
        page.clone(),
        page.tracks.len(),
        Some(PLAYLISTS),
        asked,
    );
}

/// Playlist modified by the app: its copy is worth nothing anymore.
pub(super) fn forget_playlist(state: &AppState, uuid: &str) {
    let Some(store) = state.store.clone() else {
        return;
    };
    let key = playlist_key(uuid);
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = store.remove_snapshot(&key) {
            tracing::warn!("copy {key} not cleared: {e}");
        }
    });
}

pub(super) fn save_library<T: Serialize + Clone + Send + 'static>(
    state: &AppState,
    tab: LibraryTab,
    list: &LibraryList<T>,
    asked: Asked,
) {
    save(
        state,
        tab.key().to_owned(),
        list.clone(),
        list.items.len(),
        None,
        asked,
    );
}

/// Sign-in or sign-out: the copies describe another account's library.
/// Awaited, so that no copy is read afterwards.
pub(super) async fn clear(state: &AppState) {
    let Some(store) = state.store.clone() else {
        return;
    };
    let cleared = tauri::async_runtime::spawn_blocking(move || store.clear_snapshots()).await;
    match cleared {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::warn!("list copies not cleared: {e}"),
        Err(e) => tracing::warn!("list copies not cleared: {e}"),
    }
}

async fn load<T: DeserializeOwned + Send + 'static>(
    store: Option<Arc<Store>>,
    key: String,
) -> Option<T> {
    let store = store?;
    let read = tauri::async_runtime::spawn_blocking(move || {
        let read = store.get_snapshot::<T>(&key);
        (key, read)
    })
    .await;
    match read {
        Ok((_, Ok(value))) => value,
        Ok((key, Err(e))) => {
            tracing::warn!("copy {key} unreadable: {e}");
            None
        }
        Err(e) => {
            tracing::warn!("reading a copy interrupted: {e}");
            None
        }
    }
}

fn save<T: Serialize + Send + 'static>(
    state: &AppState,
    key: String,
    value: T,
    size: usize,
    limit: Option<SnapshotLimit>,
    asked: Asked,
) {
    let (Some(store), Asked(Some(generation))) = (state.store.clone(), asked) else {
        return;
    };
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = store.put_snapshot(&key, &value, size, limit, generation) {
            tracing::warn!("copy {key} not stored: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_without_mixes() {
        let tab: LibraryTab = serde_json::from_str("\"tracks\"").unwrap();
        assert_eq!(tab, LibraryTab::Tracks);
        assert!(serde_json::from_str::<LibraryTab>("\"mixes\"").is_err());
    }

    #[test]
    fn cached_library_has_the_shape_of_the_tab() {
        let list = LibraryList {
            items: vec![ArtistSummary {
                id: 1,
                name: "a".into(),
                picture_url: None,
            }],
            truncated: false,
            total: Some(1),
            revision: None,
        };
        let json = serde_json::to_value(CachedLibrary::Artists(list.clone())).unwrap();
        assert_eq!(json, serde_json::to_value(&list).unwrap());
    }

    /// Every kind of card comes back from the disk, without Rewind's card and only in the language
    /// it was read in (#310).
    #[test]
    fn home_copy_round_trip() {
        let cards = r##"[
            {"kind":"album","id":1,"title":"A","artists":[{"id":2,"name":"B"}],"coverUrl":null,
             "coverLargeUrl":null,"color":"#112233","releaseDate":"2026-01-02","numberOfTracks":3,
             "albumType":"EP","explicit":true,"ai":false,"hires":false},
            {"kind":"artist","id":2,"name":"B","pictureUrl":null},
            {"kind":"playlist","uuid":"u","title":"P","description":null,"imageUrl":null,
             "numberOfTracks":4,"duration":5,"editorial":true,"mine":false},
            {"kind":"mix","id":"m","title":"M","subtitle":null,
             "imageUrl":"https://images.tidal.com/x?token=y","mixType":"DAILY_MIX"}
        ]"##;
        let row = HomeRow {
            key: "SHORTCUT_LIST".into(),
            title: "Shortcuts".into(),
            items: serde_json::from_str(cards).unwrap(),
            rewind: Some("Rewind 2026".into()),
        };
        let home = HomeRead {
            rows: vec![row.clone()],
            complete: true,
            user: 1,
            locale: "en_US",
        };
        let read = || {
            let json = serde_json::to_string(&HomeCopy::new(&home)).unwrap();
            serde_json::from_str::<HomeCopy>(&json).unwrap()
        };
        let expected = HomeRow {
            rewind: None,
            ..row
        };
        assert_eq!(read().rows("en_US", None), Some(vec![expected.clone()]));
        assert_eq!(read().rows("fr_FR", None), None);
        // Another account's, once the session is known (#349).
        assert_eq!(read().rows("en_US", Some(1)), Some(vec![expected.clone()]));
        assert_eq!(read().rows("en_US", Some(2)), None);
        let old = HomeCopy {
            user: None,
            ..read()
        };
        assert_eq!(old.rows("en_US", Some(2)), Some(vec![expected]));
    }

    #[test]
    fn counts_follow_the_keys_of_the_tabs() {
        let sizes = HashMap::from([
            ("library:tracks".to_owned(), LIBRARY_MAX),
            ("library:albums".to_owned(), 0),
        ]);
        let of = |count, truncated| Some(TabCount { count, truncated });
        let expected = LibraryCounts {
            tracks: of(LIBRARY_MAX, true),
            albums: of(0, false),
            ..LibraryCounts::default()
        };
        assert_eq!(LibraryCounts::new(&sizes), expected);
        for tab in [
            LibraryTab::Tracks,
            LibraryTab::Albums,
            LibraryTab::Artists,
            LibraryTab::Playlists,
        ] {
            assert!(tab.key().starts_with(LIBRARY));
        }
    }

    /// A copy saved before #309 is still shown; without a revision, it is read again in full.
    #[test]
    fn a_copy_without_a_revision_is_still_read() {
        let json = r#"{"items":[],"truncated":false,"total":3}"#;
        let list: LibraryList<TrackEntry> = serde_json::from_str(json).unwrap();
        assert_eq!((list.total, list.revision), (Some(3), None));
    }
}
