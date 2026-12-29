//! Catalog: search, albums, artists, playlists and favorites (home: `home.rs`).
//!
//! Endpoints checked with the spike: `search` (multi-types), `albums/{id}`,
//! `albums/{id}/tracks`, `artists/{id}`, `artists/{id}/toptracks`,
//! `artists/{id}/albums[?filter=EPSANDSINGLES]`, `playlists/{uuid}`,
//! `playlists/{uuid}/tracks`, `users/{id}/favorites/{tracks,albums,artists}`,
//! `users/{id}/playlistsAndFavoritePlaylists`.
//! Mixes and radios: `mix.rs`; playlist pages: `playlist.rs`; paging (`get_all`):
//! `paging.rs`.

use serde::de::DeserializeOwned;

use super::api::TidalClient;
use super::likes::LikedKind;
use super::models::{
    AlbumPage, AlbumSummary, ArtistPage, ArtistSummary, LibraryList, PlaylistSummary,
    SearchResults, Track, TrackEntry,
};
use super::raw::{
    self, RawAlbumFull, RawArtistFull, RawFavorite, RawPage, RawPlaylistEntry, RawSearch, RawTrack,
    image_url,
};
use super::{Result, TidalError, revision};

/// Page size of the paged lists.
pub(super) const PAGE_SIZE: u32 = 100;
/// `playlistsAndFavoritePlaylists` refuses more than 50 items per page (checked).
const PLAYLISTS_PAGE_SIZE: u32 = 50;
/// Cap of the tracks loaded for an album or a playlist.
pub(super) const MAX_TRACKS: usize = 10_000;
/// Cap of each library category (gitea#91: 2,000 before the parallel
/// paging). Reading a whole list must stay under `MAX_CONTEXT_LEN` (`commands/player.rs`).
pub const LIBRARY_MAX: usize = 10_000;
const TOP_TRACKS: u32 = 10;
const ARTIST_ALBUMS: u32 = 50;

impl TidalClient {
    pub async fn search(&self, query: &str, limit: u32) -> Result<SearchResults> {
        let raw: RawSearch = self
            .get(
                "search",
                &[
                    ("query", query.to_owned()),
                    ("types", "TRACKS,ALBUMS,ARTISTS,PLAYLISTS".to_owned()),
                    ("limit", limit.to_string()),
                ],
            )
            .await?;
        let user = self.user_id().await.ok();
        let mut tracks = self.remember(raw::tracks(raw.tracks.items));
        // Tracks with this name before those by artists with this name (gitea#232).
        super::rank::titles_first(&mut tracks, query);
        Ok(SearchResults {
            tracks,
            albums: raw.albums.items.into_iter().map(Into::into).collect(),
            artists: raw.artists.items.into_iter().map(Into::into).collect(),
            playlists: raw
                .playlists
                .items
                .into_iter()
                .map(|p| p.into_summary(user))
                .collect(),
        })
    }

    pub async fn album(&self, id: u64) -> Result<AlbumPage> {
        let (path, tracks_path) = (format!("albums/{id}"), format!("albums/{id}/tracks"));
        let (raw, tracks) = tokio::try_join!(
            self.get::<RawAlbumFull>(&path, &[]),
            self.get_all::<RawTrack>(&tracks_path, &[], PAGE_SIZE, MAX_TRACKS),
        )?;
        let cover_large_url = raw.cover.as_deref().map(|c| image_url(c, 640));
        let (duration, copyright) = (raw.duration, raw.copyright.clone());
        Ok(AlbumPage {
            album: raw.into(),
            cover_large_url,
            duration,
            copyright,
            tracks: self.remember(raw::tracks(tracks)),
        })
    }

    pub async fn artist(&self, id: u64) -> Result<ArtistPage> {
        let top = [("limit", TOP_TRACKS.to_string())];
        let albums = [("limit", ARTIST_ALBUMS.to_string())];
        let singles = [
            ("limit", ARTIST_ALBUMS.to_string()),
            ("filter", "EPSANDSINGLES".to_owned()),
        ];
        let path = format!("artists/{id}");
        let (top_path, albums_path) = (format!("{path}/toptracks"), format!("{path}/albums"));
        let (artist, top_tracks, albums, singles) = tokio::try_join!(
            self.get::<RawArtistFull>(&path, &[]),
            self.get::<RawPage<RawTrack>>(&top_path, &top),
            self.get::<RawPage<RawAlbumFull>>(&albums_path, &albums),
            self.get::<RawPage<RawAlbumFull>>(&albums_path, &singles),
        )?;
        Ok(ArtistPage {
            artist: artist.into(),
            top_tracks: self.remember(raw::tracks(top_tracks.items)),
            albums: albums.items.into_iter().map(Into::into).collect(),
            singles: singles.items.into_iter().map(Into::into).collect(),
        })
    }

    /// Favorite tracks, most recent first, with the date of the like.
    pub async fn favorite_tracks(&self) -> Result<LibraryList<TrackEntry>> {
        self.favorite_tracks_since(None).await?.ok_or_else(|| {
            TidalError::Decode("favorites/tracks: list missing without a revision".into())
        })
    }

    /// `None` if they did not change since `known` (the `revision` of a list read less than a day
    /// ago), otherwise the whole list (#309).
    pub async fn favorite_tracks_since(
        &self,
        known: Option<&str>,
    ) -> Result<Option<LibraryList<TrackEntry>>> {
        let since = self.account_mark();
        let mark = self.likes.mark();
        let now = revision::now_secs();
        let known = known.and_then(|r| revision::usable(r, now));
        let read = self.favorites_since("tracks", known).await?;
        let Some(raw): Option<LibraryList<RawFavorite<RawTrack>>> = read else {
            return Ok(None);
        };
        let etag = raw.revision.clone();
        self.for_account(since, || {
            let entries = raw.items.iter();
            self.availability
                .record(entries.map(|f| (f.item.track_id(), f.item.streamable())));
        })
        .await;
        let mut list = map_list(raw, |items| {
            self.remember_entries(raw::favorite_entries(items))
        });
        list.revision = etag.map(|etag| revision::dated(&etag, now));
        // Full list: it is authoritative for the hearts (likes made on another device).
        if !list.truncated {
            let ids = list.items.iter().map(|e| e.track.id).collect();
            self.for_account(since, || self.likes.replace(LikedKind::Tracks(ids), mark))
                .await;
        }
        Ok(Some(list))
    }

    pub async fn favorite_albums(&self) -> Result<LibraryList<AlbumSummary>> {
        let since = self.account_mark();
        let mark = self.likes.mark();
        let raw: LibraryList<RawFavorite<RawAlbumFull>> = self.favorites("albums").await?;
        let list: LibraryList<AlbumSummary> = map_list(raw, |items| {
            items.into_iter().map(|f| f.item.into()).collect()
        });
        if !list.truncated {
            let ids = list.items.iter().map(|a| a.id).collect();
            self.for_account(since, || self.likes.replace(LikedKind::Albums(ids), mark))
                .await;
        }
        Ok(list)
    }

    pub async fn favorite_artists(&self) -> Result<LibraryList<ArtistSummary>> {
        let since = self.account_mark();
        let mark = self.likes.mark();
        let raw: LibraryList<RawFavorite<RawArtistFull>> = self.favorites("artists").await?;
        let list: LibraryList<ArtistSummary> = map_list(raw, |items| {
            items.into_iter().map(|f| f.item.into()).collect()
        });
        if !list.truncated {
            let ids = list.items.iter().map(|a| a.id).collect();
            self.for_account(since, || self.likes.replace(LikedKind::Artists(ids), mark))
                .await;
        }
        Ok(list)
    }

    /// Playlists created by the user and followed playlists.
    pub async fn library_playlists(&self) -> Result<LibraryList<PlaylistSummary>> {
        let since = self.account_mark();
        let mark = self.likes.mark();
        let user = self.user_id().await?;
        let raw: LibraryList<RawPlaylistEntry> = self
            .get_list(
                &format!("users/{user}/playlistsAndFavoritePlaylists"),
                &[],
                PLAYLISTS_PAGE_SIZE,
                LIBRARY_MAX,
            )
            .await?;
        let list: LibraryList<PlaylistSummary> = map_list(raw, |items| {
            items
                .into_iter()
                .map(|e| e.playlist.into_summary(Some(user)))
                .collect()
        });
        // Only other people's playlists can be followed; yours have no button.
        if !list.truncated {
            let followed = list.items.iter().filter(|p| !p.mine);
            let uuids = followed.map(|p| p.uuid.clone()).collect();
            self.for_account(since, || {
                self.likes.replace(LikedKind::Playlists(uuids), mark)
            })
            .await;
        }
        Ok(list)
    }

    async fn favorites<T: DeserializeOwned>(&self, kind: &str) -> Result<LibraryList<T>> {
        self.favorites_since(kind, None)
            .await?
            .ok_or_else(|| TidalError::Decode(format!("favorites/{kind}: unchanged")))
    }

    async fn favorites_since<T: DeserializeOwned>(
        &self,
        kind: &str,
        known: Option<&str>,
    ) -> Result<Option<LibraryList<T>>> {
        let user = self.user_id().await?;
        self.get_list_since(
            &format!("users/{user}/favorites/{kind}"),
            &[
                ("order", "DATE".to_owned()),
                ("orderDirection", "DESC".to_owned()),
            ],
            PAGE_SIZE,
            LIBRARY_MAX,
            known,
        )
        .await
    }

    /// Waits for the stored session if it is not restored yet (#310).
    pub(super) async fn user_id(&self) -> Result<u64> {
        self.current_session()
            .await?
            .map(|s| s.user_id)
            .ok_or(TidalError::NotLoggedIn)
    }

    /// Adds the tracks to the cache (queue display) and returns them.
    pub(super) fn remember(&self, tracks: Vec<Track>) -> Vec<Track> {
        self.cache.insert_all(&tracks);
        tracks
    }

    /// Like `remember`, for list tracks (only the `Track` goes into the cache).
    pub(super) fn remember_entries(&self, entries: Vec<TrackEntry>) -> Vec<TrackEntry> {
        self.cache.insert_all(entries.iter().map(|e| &e.track));
        entries
    }
}

/// Converts the items of a list while keeping what it says about its truncation. The ETag is not a
/// `revision` that can be given back (`revision.rs`): left out.
fn map_list<A, B>(list: LibraryList<A>, convert: impl FnOnce(Vec<A>) -> Vec<B>) -> LibraryList<B> {
    LibraryList {
        items: convert(list.items),
        truncated: list.truncated,
        total: list.total,
        revision: None,
    }
}
