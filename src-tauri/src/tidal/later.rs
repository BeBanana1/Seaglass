//! "Save for later" (gitea#196): a TIDAL list where tracks, albums, artists and playlists are
//! set aside. It only exists in the official JSON:API (`openapi.tidal.com/v2`), which
//! accepts the PKCE client's token. Verified on 2026-11-05
//! (`cargo test live_later -- --ignored --nocapture`):
//!
//! - GET `userCollectionSaveForLaters/me/relationships/items` → `{data: [{id, type, meta:
//!   {addedAt}}], links: {next, meta: {nextCursor}}}`, most recent first, 20 per page,
//!   next page through `page[cursor]`; `type` is `tracks`, `albums`, `artists`,
//!   `playlists` or `videos` (ignored: the app does not read videos).
//! - POST (add) and DELETE (remove) on the same path, body `{data: [{id, type}]}` as
//!   `application/vnd.api+json`, 20 items at most. A duplicate comes back in
//!   `meta.skipped` (`ALREADY_PRESENT`) without an error; removal is idempotent.
//!
//! Only the identifiers come from this API: tracks, albums, artists and playlists are read
//! again through the v1 API, like the rest of the app (the track cache is used first).

use std::collections::{HashMap, HashSet};

use reqwest::Method;
use serde::Deserialize;

use super::api::{Call, OPEN_API};
use super::date::timestamp_ms;
use super::likes::FIRST_READS;
use super::models::{
    AlbumSummary, ArtistSummary, LaterItem, LibraryList, LikeTarget, LikedIds, PlaylistSummary,
    TrackEntry, TrackId,
};
use super::paging::try_join_bounded;
use super::raw::{RawAlbumFull, RawArtistFull, RawPlaylist};
use super::{Result, TidalClient, TidalError};
use crate::i18n::tr;

const ITEMS_PATH: &str = "userCollectionSaveForLaters/me/relationships/items";
/// Pages read at most (20 items each): beyond that, the list is reported as truncated.
const MAX_PAGES: usize = 50;
/// Resolution requests in flight at once.
const PARALLEL: usize = 6;
/// Albums per `albums?ids=` request.
const ALBUM_CHUNK: usize = 50;

/// An item of the list, as the API describes it.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum LaterRef {
    Track(TrackId),
    Album(u64),
    Artist(u64),
    Playlist(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct LaterEntry {
    pub target: LaterRef,
    pub added_at: Option<i64>,
}

/// Artists read by identifier.
#[derive(Debug, Default)]
pub struct ArtistsRead {
    pub found: HashMap<u64, ArtistSummary>,
    /// Refused or unreadable, without being gone from the catalog: another read may give them.
    pub unread: HashSet<u64>,
}

impl TidalClient {
    /// Identifiers of the list, loaded on the first call then kept up to date.
    pub async fn later_ids(&self) -> Result<LikedIds> {
        if let Some(ids) = self.later.get() {
            return Ok(ids);
        }
        let _guard = self.later_lock.lock().await;
        for last in FIRST_READS {
            if let Some(ids) = self.later.get() {
                return Ok(ids);
            }
            let since = self.account_mark();
            let mark = self.later.mark();
            let (entries, _) = self.later_entries().await?;
            let mark = (!last).then_some(mark);
            self.for_account(since, || self.later.load(ids_of(&entries), mark))
                .await;
        }
        Ok(self.later.get().unwrap_or_default())
    }

    /// The whole list, from most recent to oldest; items that became unavailable are
    /// omitted.
    pub async fn save_for_later(&self) -> Result<LibraryList<LaterItem>> {
        let since = self.account_mark();
        let mark = self.later.mark();
        let (entries, truncated) = self.later_entries().await?;
        self.for_account(since, || self.later.load(ids_of(&entries), Some(mark)))
            .await;
        let items = self.resolve(&entries).await?;
        Ok(LibraryList {
            total: Some(u32::try_from(entries.len()).unwrap_or(u32::MAX)),
            items,
            truncated,
            revision: None,
        })
    }

    /// Adds to the list or removes. Mixes do not go in (refused by the API).
    pub async fn set_saved_for_later(&self, target: &LikeTarget, saved: bool) -> Result<()> {
        let since = self.account_mark();
        let (kind, id) = match target {
            LikeTarget::Track { id } => ("tracks", id.to_string()),
            LikeTarget::Album { id } => ("albums", id.to_string()),
            LikeTarget::Artist { id } => ("artists", id.to_string()),
            LikeTarget::Playlist { uuid } => ("playlists", uuid.clone()),
            LikeTarget::Mix { .. } => {
                return Err(TidalError::Decode(
                    tr(
                        "un mix ne peut pas être enregistré pour plus tard",
                        "a mix cannot be saved for later",
                    )
                    .into(),
                ));
            }
        };
        let body = serde_json::json!({ "data": [{ "id": id, "type": kind }] });
        let mut call = Call::get(OPEN_API, ITEMS_PATH, &[]);
        call.method = if saved { Method::POST } else { Method::DELETE };
        call.json = Some(&body);
        self.call(&call).await?;
        self.for_account(since, || self.later.set(target, saved))
            .await;
        Ok(())
    }

    /// All the pages of identifiers; `true` if the page cap truncated the list.
    async fn later_entries(&self) -> Result<(Vec<LaterEntry>, bool)> {
        let mut entries = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let sent_cursor = cursor.take();
            let query: Vec<(&str, String)> = sent_cursor
                .as_ref()
                .map(|c| vec![("page[cursor]", c.clone())])
                .unwrap_or_default();
            let page: RawItems = self
                .call(&Call::get(OPEN_API, ITEMS_PATH, &query))
                .await?
                .json()
                .await?;
            entries.extend(page.data.into_iter().filter_map(parse_entry));
            match page.links.and_then(RawLinks::next_cursor) {
                Some(next) if sent_cursor.as_deref() != Some(next.as_str()) => cursor = Some(next),
                Some(_) => {
                    tracing::warn!("{ITEMS_PATH}: repeated cursor, stopping pagination");
                    return Ok((entries, true));
                }
                None => return Ok((entries, false)),
            }
        }
        Ok((entries, true))
    }

    /// Reads each item again through the v1 API, in the list's order.
    async fn resolve(&self, entries: &[LaterEntry]) -> Result<Vec<LaterItem>> {
        let mut tracks = Vec::new();
        let mut albums = Vec::new();
        let mut artists = Vec::new();
        let mut playlists = Vec::new();
        for entry in entries {
            match &entry.target {
                LaterRef::Track(id) => tracks.push(*id),
                LaterRef::Album(id) => albums.push(*id),
                LaterRef::Artist(id) => artists.push(*id),
                LaterRef::Playlist(uuid) => playlists.push(uuid.as_str()),
            }
        }
        let (tracks, albums, artists, playlists) = tokio::try_join!(
            self.later_tracks(&tracks),
            self.later_albums(&albums),
            self.artists_by_id(&artists),
            self.later_playlists(&playlists),
        )?;
        Ok(assemble(entries, tracks, albums, artists.found, playlists))
    }

    async fn later_tracks(&self, ids: &[TrackId]) -> Result<HashMap<TrackId, TrackEntry>> {
        let mut futures = Vec::new();
        for &id in ids {
            futures.push(async move { looked_up(self.track(id).await) });
        }
        let found = try_join_bounded(futures, PARALLEL).await?;
        Ok(found
            .into_iter()
            .filter_map(Lookup::found)
            .map(|track| {
                let entry = TrackEntry {
                    track,
                    added_at: None,
                };
                (entry.track.id, entry)
            })
            .collect())
    }

    async fn later_albums(&self, ids: &[u64]) -> Result<HashMap<u64, AlbumSummary>> {
        let mut futures = Vec::new();
        for chunk in ids.chunks(ALBUM_CHUNK) {
            let query = [(
                "ids",
                chunk
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            )];
            futures.push(async move { self.get::<Vec<RawAlbumFull>>("albums", &query).await });
        }
        let found = try_join_bounded(futures, PARALLEL).await?;
        Ok(found
            .into_iter()
            .flatten()
            .map(|raw| {
                let album: AlbumSummary = raw.into();
                (album.id, album)
            })
            .collect())
    }

    /// Artists by identifier ("Save for later", photos for the listening statistics, gitea#326);
    /// an artist that disappeared is absent from the result.
    pub async fn artists_by_id(&self, ids: &[u64]) -> Result<ArtistsRead> {
        let mut futures = Vec::new();
        for &id in ids {
            let path = format!("artists/{id}");
            futures.push(async move { looked_up(self.get::<RawArtistFull>(&path, &[]).await) });
        }
        let mut read = ArtistsRead::default();
        for (&id, artist) in ids.iter().zip(try_join_bounded(futures, PARALLEL).await?) {
            match artist {
                Lookup::Found(raw) => {
                    let artist: ArtistSummary = raw.into();
                    read.found.insert(artist.id, artist);
                }
                Lookup::Gone => {}
                Lookup::Unreadable => {
                    read.unread.insert(id);
                }
            }
        }
        Ok(read)
    }

    async fn later_playlists(&self, uuids: &[&str]) -> Result<HashMap<String, PlaylistSummary>> {
        let user = self.user_id().await.ok();
        let mut futures = Vec::new();
        for uuid in uuids {
            let path = format!("playlists/{uuid}");
            futures.push(async move { looked_up(self.get::<RawPlaylist>(&path, &[]).await) });
        }
        let found = try_join_bounded(futures, PARALLEL).await?;
        Ok(found
            .into_iter()
            .filter_map(Lookup::found)
            .map(|raw| {
                let playlist = raw.into_summary(user);
                (playlist.uuid.clone(), playlist)
            })
            .collect())
    }
}

/// Item asked by its identifier.
#[derive(Debug, PartialEq)]
enum Lookup<T> {
    Found(T),
    /// Removed from the catalog.
    Gone,
    /// Refused or in an unknown form: left out of the list, but it still exists.
    Unreadable,
}

impl<T> Lookup<T> {
    fn found(self) -> Option<T> {
        match self {
            Self::Found(value) => Some(value),
            Self::Gone | Self::Unreadable => None,
        }
    }
}

/// An item that is not found or unreadable is omitted; a network or session error fails the whole
/// list, and so do a timeout (408) and a rate limit (429), which say nothing of the item (#409).
fn looked_up<T>(result: Result<T>) -> Result<Lookup<T>> {
    match result {
        Ok(value) => Ok(Lookup::Found(value)),
        Err(TidalError::Api { status: 404, .. }) => Ok(Lookup::Gone),
        Err(TidalError::Api { status, message })
            if (400..500).contains(&status) && !matches!(status, 401 | 408 | 429) =>
        {
            tracing::debug!("item refused ({status}): {message}");
            Ok(Lookup::Unreadable)
        }
        Err(TidalError::Decode(e)) => {
            tracing::debug!("item unreadable: {e}");
            Ok(Lookup::Unreadable)
        }
        Err(e) => Err(e),
    }
}

fn ids_of(entries: &[LaterEntry]) -> LikedIds {
    let mut ids = LikedIds::default();
    for entry in entries {
        match &entry.target {
            LaterRef::Track(id) => ids.tracks.push(*id),
            LaterRef::Album(id) => ids.albums.push(*id),
            LaterRef::Artist(id) => ids.artists.push(*id),
            LaterRef::Playlist(uuid) => ids.playlists.push(uuid.clone()),
        }
    }
    ids
}

/// Puts the re-read items back in the list's order; a track keeps its added date.
fn assemble(
    entries: &[LaterEntry],
    mut tracks: HashMap<TrackId, TrackEntry>,
    mut albums: HashMap<u64, AlbumSummary>,
    mut artists: HashMap<u64, ArtistSummary>,
    mut playlists: HashMap<String, PlaylistSummary>,
) -> Vec<LaterItem> {
    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let item = match &entry.target {
            // `remove`: a possible duplicate only appears once.
            LaterRef::Track(id) => tracks.remove(id).map(|mut t| {
                t.added_at = entry.added_at;
                LaterItem::Track(t)
            }),
            LaterRef::Album(id) => albums.remove(id).map(LaterItem::Album),
            LaterRef::Artist(id) => artists.remove(id).map(LaterItem::Artist),
            LaterRef::Playlist(uuid) => playlists.remove(uuid).map(LaterItem::Playlist),
        };
        items.extend(item);
    }
    items
}

fn parse_entry(raw: RawRef) -> Option<LaterEntry> {
    let target = match raw.kind.as_str() {
        "tracks" => LaterRef::Track(TrackId(raw.id.parse().ok()?)),
        "albums" => LaterRef::Album(raw.id.parse().ok()?),
        "artists" => LaterRef::Artist(raw.id.parse().ok()?),
        // The uuid ends up in a request path: it is checked.
        "playlists" if is_uuid(&raw.id) => LaterRef::Playlist(raw.id),
        _ => return None,
    };
    Some(LaterEntry {
        target,
        added_at: raw
            .meta
            .and_then(|m| m.added_at)
            .as_deref()
            .and_then(timestamp_ms),
    })
}

/// `8-4-4-4-12` hexadecimal characters.
fn is_uuid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, n)| g.len() == n && g.chars().all(|c| c.is_ascii_hexdigit()))
}

#[derive(Deserialize)]
struct RawItems {
    #[serde(default)]
    data: Vec<RawRef>,
    links: Option<RawLinks>,
}

#[derive(Deserialize)]
struct RawRef {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    meta: Option<RawRefMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRefMeta {
    added_at: Option<String>,
}

#[derive(Deserialize)]
struct RawLinks {
    next: Option<String>,
    meta: Option<RawLinksMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLinksMeta {
    next_cursor: Option<String>,
}

impl RawLinks {
    /// Cursor of the next page, only if `next` exists.
    fn next_cursor(self) -> Option<String> {
        self.next?;
        self.meta?.next_cursor.filter(|c| !c.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "4ba30155-d807-446f-9e53-b67520ccfe83";

    #[test]
    fn parses_a_page() {
        let json = format!(
            r#"{{"data":[
                {{"id":"156749595","type":"tracks","meta":{{"addedAt":"2026-11-05T22:36:44.249097Z"}}}},
                {{"id":"574131217","type":"albums","meta":{{"addedAt":"2026-11-05T12:48:04.170046Z"}}}},
                {{"id":"12979","type":"artists"}},
                {{"id":"{UUID}","type":"playlists"}},
                {{"id":"../ids","type":"playlists"}},
                {{"id":"42","type":"videos"}},
                {{"id":"abc","type":"tracks"}}
            ],
            "links":{{"self":"/x","next":"/x?page%5Bcursor%5D=20","meta":{{"nextCursor":"20"}}}}}}"#
        );
        let page: RawItems = serde_json::from_str(&json).unwrap();
        let cursor = page.links.and_then(RawLinks::next_cursor);
        let entries: Vec<LaterEntry> = page.data.into_iter().filter_map(parse_entry).collect();
        assert_eq!(cursor.as_deref(), Some("20"));
        let targets: Vec<&LaterRef> = entries.iter().map(|e| &e.target).collect();
        assert_eq!(
            targets,
            [
                &LaterRef::Track(TrackId(156_749_595)),
                &LaterRef::Album(574_131_217),
                &LaterRef::Artist(12_979),
                &LaterRef::Playlist(UUID.to_owned()),
            ]
        );
        assert_eq!(entries[0].added_at, Some(1_793_918_204_249));
        assert_eq!(entries[2].added_at, None);
    }

    #[test]
    fn last_page_has_no_cursor() {
        let page: RawItems = serde_json::from_str(r#"{"data":[],"links":{"self":"/x"}}"#).unwrap();
        assert_eq!(page.links.and_then(RawLinks::next_cursor), None);
        let page: RawItems = serde_json::from_str(r#"{"data":[]}"#).unwrap();
        assert!(page.links.is_none());
    }

    fn album(id: u64) -> AlbumSummary {
        AlbumSummary {
            id,
            title: format!("album {id}"),
            cover_url: None,
            cover_large_url: None,
            artists: vec![],
            release_date: None,
            number_of_tracks: None,
            duration: None,
            album_type: None,
            explicit: false,
            ai: false,
            hires: false,
            color: None,
        }
    }

    #[test]
    fn assemble_keeps_order_and_skips_missing() {
        let entries = vec![
            LaterEntry {
                target: LaterRef::Album(2),
                added_at: Some(10),
            },
            LaterEntry {
                target: LaterRef::Album(1),
                added_at: Some(5),
            },
            LaterEntry {
                target: LaterRef::Artist(9),
                added_at: None,
            },
        ];
        let albums = HashMap::from([(1, album(1)), (2, album(2))]);
        let items = assemble(
            &entries,
            HashMap::new(),
            albums,
            HashMap::new(),
            HashMap::new(),
        );
        assert_eq!(
            items,
            [LaterItem::Album(album(2)), LaterItem::Album(album(1))]
        );
        let ids = ids_of(&entries);
        assert_eq!(ids.albums, [2, 1]);
        assert_eq!(ids.artists, [9]);
    }

    #[test]
    fn gone_items_are_skipped_but_not_session_errors() {
        let api = |status| TidalError::Api {
            status,
            message: String::new(),
        };
        let read = |error| looked_up::<()>(Err(error));
        assert_eq!(read(api(404)).unwrap(), Lookup::Gone);
        for error in [api(403), TidalError::Decode("no id".into())] {
            assert_eq!(read(error).unwrap(), Lookup::Unreadable);
        }
        assert!(read(api(401)).is_err());
        assert!(read(api(500)).is_err());
        assert!(read(TidalError::NotLoggedIn).is_err());
    }

    /// Taken for a track removed from the catalog, a rate limit left items out of the list and
    /// stored artists without a picture for good (#409).
    #[test]
    fn a_rate_limit_or_a_timeout_says_nothing_of_the_item() {
        for status in [408, 429] {
            let message = String::new();
            let read = looked_up::<()>(Err(TidalError::Api { status, message }));
            assert!(read.is_err(), "{status}");
        }
    }
}
