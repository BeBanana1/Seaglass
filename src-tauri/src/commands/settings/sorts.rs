//! Sort remembered per list (gitea#93): each playlist, and each tab of the library, keeps the
//! last sort chosen. Pure logic: the list is stored in `UiSettings::sorts`, the
//! most recently sorted first. The filter is not remembered.

use crate::i18n::tr;
use serde::{Deserialize, Serialize};

use super::pins::is_uuid;

/// Maximum number of remembered lists; beyond it, the least recently sorted is forgotten.
pub const MAX_SORTS: usize = 200;

/// Identifier of Library › Tracks.
const LIKED_TRACKS: &str = "likedTracks";
/// Library › Albums and Artists: the service gives them from newest to oldest too.
const ALBUMS: &str = "libraryAlbums";
const ARTISTS: &str = "libraryArtists";
const PLAYLISTS: &str = "libraryPlaylists";
/// "Save for later": its albums and playlists, newest to oldest as well (#369).
const LATER_CARDS: &str = "laterCards";

/// Tab of the library; any other list is a playlist (uuid).
fn is_library(list: &str) -> bool {
    [LIKED_TRACKS, ALBUMS, ARTISTS, PLAYLISTS, LATER_CARDS].contains(&list)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum SortKey {
    /// Playlist order; the service's order for the playlists of the library.
    Position,
    /// Date added (or liked).
    Added,
    Title,
    Artist,
    Album,
    Duration,
    /// Release date of an album.
    Year,
    /// Number of tracks of a playlist.
    Tracks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct TrackSort {
    pub key: SortKey,
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct ListSort {
    /// Playlist uuid (lowercase), or a tab of the library: `likedTracks`, `libraryAlbums`,
    /// `libraryArtists`, `libraryPlaylists`, `laterCards`.
    pub list: String,
    #[serde(flatten)]
    pub sort: TrackSort,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SortError {
    #[error("{}", tr("identifiant de liste invalide", "invalid list ID"))]
    InvalidList,
}

/// Sort displayed when nothing is remembered: the API order, i.e. the most recent like first, or
/// the playlist's own order.
fn default_sort(list: &str) -> TrackSort {
    if [LIKED_TRACKS, ALBUMS, ARTISTS, LATER_CARDS].contains(&list) {
        TrackSort {
            key: SortKey::Added,
            descending: true,
        }
    } else {
        TrackSort {
            key: SortKey::Position,
            descending: false,
        }
    }
}

/// True if the sorts coming from a backup (gitea#352) are those that `update` could have
/// saved: valid lists, no more than `MAX_SORTS`.
pub(crate) fn are_valid(sorts: &[ListSort]) -> bool {
    sorts.len() <= MAX_SORTS
        && sorts
            .iter()
            .all(|s| is_library(&s.list) || is_uuid(&s.list))
}

/// Normalizes list identifiers (lowercase playlist UUIDs, deduplicated newest-first, capped).
pub(crate) fn normalize(sorts: Vec<ListSort>) -> Vec<ListSort> {
    let mut out: Vec<ListSort> = Vec::with_capacity(sorts.len().min(MAX_SORTS));
    for mut s in sorts {
        if !is_library(&s.list) {
            if !is_uuid(&s.list) {
                continue;
            }
            s.list = s.list.to_ascii_lowercase();
        }
        if !out.iter().any(|existing| existing.list == s.list) {
            out.push(s);
            if out.len() >= MAX_SORTS {
                break;
            }
        }
    }
    out
}

/// Remembers the sort of `list` (first), or forgets it if `sort` is `None` or the default
/// sort: the list only keeps useful values.
pub fn update(
    sorts: &mut Vec<ListSort>,
    list: &str,
    sort: Option<TrackSort>,
) -> Result<(), SortError> {
    let list = if is_library(list) {
        list.to_owned()
    } else if is_uuid(list) {
        list.to_ascii_lowercase()
    } else {
        return Err(SortError::InvalidList);
    };
    sorts.retain(|s| s.list != list);
    if let Some(sort) = sort.filter(|s| *s != default_sort(&list)) {
        sorts.insert(0, ListSort { list, sort });
        sorts.truncate(MAX_SORTS);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5b";

    fn by(key: SortKey, descending: bool) -> TrackSort {
        TrackSort { key, descending }
    }

    #[test]
    fn serializes_flat() {
        let s = ListSort {
            list: UUID.into(),
            sort: by(SortKey::Title, true),
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(
            json,
            format!(r#"{{"list":"{UUID}","key":"title","descending":true}}"#)
        );
        assert_eq!(serde_json::from_str::<ListSort>(&json).unwrap(), s);
        assert!(serde_json::from_str::<TrackSort>(r#"{"key":"bpm","descending":false}"#).is_err());
    }

    #[test]
    fn latest_first_and_replaced() {
        let other = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let mut sorts = Vec::new();
        update(&mut sorts, UUID, Some(by(SortKey::Title, false))).unwrap();
        update(&mut sorts, LIKED_TRACKS, Some(by(SortKey::Artist, false))).unwrap();
        update(&mut sorts, other, Some(by(SortKey::Duration, true))).unwrap();
        update(
            &mut sorts,
            &UUID.to_uppercase(),
            Some(by(SortKey::Album, true)),
        )
        .unwrap();
        let lists: Vec<&str> = sorts.iter().map(|s| s.list.as_str()).collect();
        assert_eq!(lists, [UUID, other, LIKED_TRACKS]);
        assert_eq!(sorts[0].sort, by(SortKey::Album, true));
    }

    #[test]
    fn default_or_none_forgets() {
        let mut sorts = Vec::new();
        update(&mut sorts, UUID, Some(by(SortKey::Title, false))).unwrap();
        update(&mut sorts, LIKED_TRACKS, Some(by(SortKey::Title, false))).unwrap();
        update(&mut sorts, UUID, Some(by(SortKey::Position, false))).unwrap();
        update(&mut sorts, LIKED_TRACKS, Some(by(SortKey::Added, true))).unwrap();
        assert!(sorts.is_empty());

        update(&mut sorts, UUID, Some(by(SortKey::Title, false))).unwrap();
        update(&mut sorts, UUID, None).unwrap();
        assert!(sorts.is_empty());

        // One list's default is not the other's.
        update(&mut sorts, UUID, Some(by(SortKey::Added, true))).unwrap();
        update(&mut sorts, LIKED_TRACKS, Some(by(SortKey::Position, false))).unwrap();
        assert_eq!(sorts.len(), 2);
    }

    #[test]
    fn library_tabs_have_their_own_sort() {
        let mut sorts = Vec::new();
        update(&mut sorts, ALBUMS, Some(by(SortKey::Year, true))).unwrap();
        update(&mut sorts, PLAYLISTS, Some(by(SortKey::Tracks, true))).unwrap();
        update(&mut sorts, ARTISTS, Some(by(SortKey::Title, false))).unwrap();
        update(&mut sorts, LATER_CARDS, Some(by(SortKey::Duration, false))).unwrap();
        assert!(are_valid(&sorts));
        assert_eq!(normalize(sorts.clone()), sorts);
        // Each one's default is the order the service gives.
        update(&mut sorts, ALBUMS, Some(by(SortKey::Added, true))).unwrap();
        update(&mut sorts, ARTISTS, Some(by(SortKey::Added, true))).unwrap();
        update(&mut sorts, PLAYLISTS, Some(by(SortKey::Position, false))).unwrap();
        update(&mut sorts, LATER_CARDS, Some(by(SortKey::Added, true))).unwrap();
        assert!(sorts.is_empty());
    }

    #[test]
    fn rejects_malformed_list() {
        let mut sorts = Vec::new();
        for bad in [
            "",
            "liked",
            "../../users/1",
            "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5g",
        ] {
            assert_eq!(
                update(&mut sorts, bad, Some(by(SortKey::Title, false))),
                Err(SortError::InvalidList),
                "{bad}"
            );
        }
        assert!(sorts.is_empty());
    }

    #[test]
    fn oldest_dropped_beyond_limit() {
        let mut sorts = Vec::new();
        for i in 0..=MAX_SORTS {
            let uuid = format!("00000000-0000-0000-0000-{i:012}");
            update(&mut sorts, &uuid, Some(by(SortKey::Title, false))).unwrap();
        }
        assert_eq!(sorts.len(), MAX_SORTS);
        assert_eq!(
            sorts[0].list,
            format!("00000000-0000-0000-0000-{MAX_SORTS:012}")
        );
        assert!(!sorts.iter().any(|s| s.list.ends_with("-000000000000")));
    }
}
