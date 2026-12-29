//! Playlist pages, kept in memory with their ETag (gitea#152).
//!
//! Reading a playlist means its header (`playlists/{uuid}`) plus all the pages of
//! `playlists/{uuid}/tracks`: 0.6-0.85 s for 484 tracks. The header's ETag changes on
//! every modification (checked by `cargo test live_playlist_etag -- --ignored`): a page
//! already read is revalidated by the header alone, and its tracks are only read again if
//! the ETag changed. The UI first shows the kept copy (`cached_playlist`), then asks
//! whether the playlist changed since (`playlist_since`). Pages also survive a restart,
//! in the database (`commands::snapshots`, gitea#181), and come back here through
//! `restore_playlist`.
//!
//! Right after a change, a replica may still answer with the version before (`versions.rs`), for
//! the header as for the tracks, whose pages carry the same ETag (checked on 2026-12-29): a page is
//! only kept if neither is behind (#456).

use std::sync::Mutex;

use super::api::{API_V1, Call, TidalClient};
use super::catalog::{MAX_TRACKS, PAGE_SIZE};
#[cfg(desktop)]
use super::models::TrackEntry;
use super::models::{LibraryList, PlaylistPage};
use super::raw::{self, RawPlaylist, RawTrack};
use super::request::etag;
use super::{Result, TidalError, versions};

/// Most playlists kept.
const MAX_PLAYLISTS: usize = 20;
/// Most tracks kept, all playlists together (the most recent one is always kept). Lower on a
/// phone, like the track cache (#276).
#[cfg(not(mobile))]
const MAX_CACHED_TRACKS: usize = 20_000;
#[cfg(mobile)]
const MAX_CACHED_TRACKS: usize = 8_000;

impl TidalClient {
    /// Full page of the playlist, revalidated by its ETag if it is already kept.
    /// The UI goes through `playlist_since`; used by the remote control (gitea#336) and the
    /// live tests.
    pub async fn playlist(&self, uuid: &str) -> Result<PlaylistPage> {
        self.playlist_since(uuid, None).await?.ok_or_else(|| {
            TidalError::Decode(format!("playlists/{uuid}: page missing without a revision"))
        })
    }

    /// Kept copy, no network.
    pub fn cached_playlist(&self, uuid: &str) -> Option<PlaylistPage> {
        let page = self.playlists.get(uuid)?;
        // Its tracks go back into the metadata cache: playback can start before the
        // revalidation.
        self.cache.insert_all(page.tracks.iter().map(|e| &e.track));
        Some(page)
    }

    /// Copy read back from disk at the next launch (gitea#181): kept as a page that was read,
    /// so that ETag revalidation reuses its tracks if they did not change. `since`:
    /// `account_mark` before the copy was read.
    pub async fn restore_playlist(&self, uuid: &str, page: PlaylistPage, since: u64) {
        if page.revision.is_none() {
            return;
        }
        self.cache.insert_all(page.tracks.iter().map(|e| &e.track));
        self.for_account(since, || self.playlists.put(uuid, page))
            .await;
    }

    /// `None` if the playlist did not change since `known` (its `revision` already shown),
    /// otherwise the up-to-date page.
    pub async fn playlist_since(
        &self,
        uuid: &str,
        known: Option<&str>,
    ) -> Result<Option<PlaylistPage>> {
        let since = self.account_mark();
        let cached = self.playlists.get(uuid);
        if known.is_none() && cached.is_none() {
            // Nothing to revalidate: header and tracks in parallel.
            let (head, tracks) =
                tokio::try_join!(self.playlist_head(uuid), self.playlist_list(uuid),)?;
            return Ok(Some(self.keep(uuid, head, tracks, since).await?));
        }
        let (head, etag) = self.playlist_head(uuid).await?;
        if etag.is_some() && etag.as_deref() == known {
            return Ok(None);
        }
        let user = self.user_id().await.ok();
        if let Some(mut page) = cached.filter(|c| c.revision.is_some() && c.revision == etag) {
            // Same tracks; the header read again is taken over and written back (track count, image).
            page.playlist = head.into_summary(user);
            self.for_account(since, || self.playlists.put(uuid, page.clone()))
                .await;
            self.cache.insert_all(page.tracks.iter().map(|e| &e.track));
            return Ok(Some(page));
        }
        let tracks = self.playlist_list(uuid).await?;
        Ok(Some(self.keep(uuid, (head, etag), tracks, since).await?))
    }

    /// Tracks of a playlist in order, for the library export (gitea#330), and whether some are
    /// missing past the loading cap: the kept copy if it is up to date, otherwise a read that does
    /// not replace the kept pages (an export of 200 playlists would flush the cache of the 20 last
    /// opened).
    #[cfg(desktop)]
    pub async fn playlist_tracks(&self, uuid: &str) -> Result<(Vec<TrackEntry>, bool)> {
        if self.playlists.get(uuid).is_some() {
            let page = self.playlist(uuid).await?;
            let announced = page.playlist.number_of_tracks.unwrap_or(0) as usize;
            let truncated = page.tracks.len() >= MAX_TRACKS && announced > page.tracks.len();
            return Ok((page.tracks, truncated));
        }
        let list = self.playlist_list(uuid).await?;
        Ok((raw::playlist_entries(list.items), list.truncated))
    }

    /// Header of the playlist and its ETag. No ETag if it is older than the last change made here,
    /// even after a few reads: such a header says nothing of the playlist as it is now.
    async fn playlist_head(&self, uuid: &str) -> Result<(RawPlaylist, Option<String>)> {
        let path = format!("playlists/{uuid}");
        let mut attempt = 1;
        loop {
            let resp = self.call(&Call::get(API_V1, &path, &[])).await?;
            let etag = etag(&resp);
            let head = resp.json().await.map_err(|e| super::json_error(&path, e))?;
            match etag {
                Some(etag) if self.versions.is_stale(uuid, &etag) => {
                    tracing::debug!("playlist behind the last change, read again ({attempt})");
                    if attempt == versions::ATTEMPTS {
                        return Ok((head, None));
                    }
                }
                etag => return Ok((head, etag)),
            }
            attempt += 1;
            tokio::time::sleep(versions::DELAY).await;
        }
    }

    /// Tracks of the playlist, with their ETag as `revision`.
    async fn playlist_list(&self, uuid: &str) -> Result<LibraryList<RawTrack>> {
        let path = format!("playlists/{uuid}/tracks");
        self.get_list(&path, &[], PAGE_SIZE, MAX_TRACKS).await
    }

    /// `tracks`, read again while they are behind the header (`etag`): the two come from different
    /// replicas. Still behind after a few reads: returned as they are.
    async fn catch_up(
        &self,
        uuid: &str,
        etag: Option<&str>,
        mut tracks: LibraryList<RawTrack>,
    ) -> Result<LibraryList<RawTrack>> {
        let path = format!("playlists/{uuid}/tracks");
        for _ in 1..versions::ATTEMPTS {
            if !is_behind(&tracks, etag) {
                break;
            }
            tracing::debug!("tracks behind their playlist, read again");
            tokio::time::sleep(versions::DELAY).await;
            // The same version again does not have to be downloaded.
            let known = tracks.revision.as_deref();
            let read = self
                .get_list_since(&path, &[], PAGE_SIZE, MAX_TRACKS, known)
                .await?;
            tracks = read.unwrap_or(tracks);
        }
        Ok(tracks)
    }

    async fn keep(
        &self,
        uuid: &str,
        (head, etag): (RawPlaylist, Option<String>),
        tracks: LibraryList<RawTrack>,
        since: u64,
    ) -> Result<PlaylistPage> {
        let tracks = self.catch_up(uuid, etag.as_deref(), tracks).await?;
        let user = self.user_id().await.ok();
        let revision = etag.filter(|etag| !is_behind(&tracks, Some(etag)));
        let page = PlaylistPage {
            playlist: head.into_summary(user),
            tracks: self.remember_entries(raw::playlist_entries(tracks.items)),
            revision,
        };
        // Without an ETag, nothing would tell whether the copy is still right.
        if page.revision.is_some() {
            self.for_account(since, || self.playlists.put(uuid, page.clone()))
                .await;
        } else {
            self.playlists.remove(uuid);
        }
        Ok(page)
    }
}

/// The tracks are those of an earlier version than `etag`, the header's.
fn is_behind(tracks: &LibraryList<RawTrack>, etag: Option<&str>) -> bool {
    let (Some(revision), Some(etag)) = (tracks.revision.as_deref(), etag) else {
        return false;
    };
    versions::is_older(revision, etag)
}

/// Last pages read, the most recent first.
#[derive(Default)]
pub(super) struct PlaylistCache {
    entries: Mutex<Vec<(String, PlaylistPage)>>,
}

impl PlaylistCache {
    fn get(&self, uuid: &str) -> Option<PlaylistPage> {
        let mut entries = self.entries.lock().ok()?;
        let i = entries.iter().position(|(u, _)| u == uuid)?;
        let entry = entries.remove(i);
        let page = entry.1.clone();
        entries.insert(0, entry);
        Some(page)
    }

    fn put(&self, uuid: &str, page: PlaylistPage) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        entries.retain(|(u, _)| u != uuid);
        entries.insert(0, (uuid.to_owned(), page));
        trim(&mut entries);
    }

    /// Playlist modified by the app: the kept copy is worth nothing anymore.
    pub(super) fn remove(&self, uuid: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|(u, _)| u != uuid);
        }
    }

    /// Sign-out: `mine` depends on the account.
    pub(super) fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }
}

/// Keeps at most `MAX_PLAYLISTS` pages and `MAX_CACHED_TRACKS` tracks, starting from the
/// most recent; the first is kept even if it alone exceeds the track limit.
fn trim(entries: &mut Vec<(String, PlaylistPage)>) {
    let mut total = 0;
    let keep = entries
        .iter()
        .take(MAX_PLAYLISTS)
        .position(|(_, p)| {
            total += p.tracks.len();
            total > MAX_CACHED_TRACKS
        })
        .map_or(MAX_PLAYLISTS, |i| i.max(1));
    entries.truncate(keep);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tidal::models::{AlbumRef, PlaylistSummary, Track, TrackEntry, TrackId};

    pub(crate) fn page(uuid: &str, tracks: usize) -> PlaylistPage {
        let track = Track {
            id: TrackId(1),
            title: "t".into(),
            version: None,
            duration: 100,
            artists: Vec::new(),
            album: AlbumRef {
                id: 1,
                title: "a".into(),
                cover_url: None,
                cover_small_url: None,
                cover_large_url: None,
                color: None,
            },
            explicit: false,
            ai: false,
            hires: false,
            isrc: None,
        };
        PlaylistPage {
            playlist: PlaylistSummary {
                uuid: uuid.to_owned(),
                title: uuid.to_owned(),
                description: None,
                image_url: None,
                number_of_tracks: None,
                duration: None,
                editorial: false,
                mine: false,
            },
            tracks: vec![
                TrackEntry {
                    track,
                    added_at: None,
                };
                tracks
            ],
            revision: Some(format!("etag-{uuid}")),
        }
    }

    fn uuids(cache: &PlaylistCache) -> Vec<String> {
        let entries = cache.entries.lock().unwrap();
        entries.iter().map(|(u, _)| u.clone()).collect()
    }

    #[test]
    fn tracks_behind_their_header_are_told() {
        let read = |revision: Option<&str>| LibraryList {
            items: Vec::<RawTrack>::new(),
            truncated: false,
            total: None,
            revision: revision.map(str::to_owned),
        };
        let etag = Some("\"20\"");
        assert!(is_behind(&read(Some("\"10\"")), etag));
        assert!(!is_behind(&read(Some("\"20\"")), etag));
        // Changed between the two reads: the next header will differ, and all is read again.
        assert!(!is_behind(&read(Some("\"30\"")), etag));
        assert!(!is_behind(&read(None), etag));
        assert!(!is_behind(&read(Some("\"10\"")), None));
    }

    #[test]
    fn get_moves_to_front() {
        let cache = PlaylistCache::default();
        cache.put("a", page("a", 1));
        cache.put("b", page("b", 1));
        assert_eq!(uuids(&cache), ["b", "a"]);
        assert_eq!(cache.get("a").unwrap().revision.as_deref(), Some("etag-a"));
        assert_eq!(uuids(&cache), ["a", "b"]);
        assert!(cache.get("c").is_none());
    }

    #[test]
    fn put_replaces_and_remove_forgets() {
        let cache = PlaylistCache::default();
        cache.put("a", page("a", 1));
        cache.put("b", page("b", 1));
        cache.put("a", page("a", 3));
        assert_eq!(uuids(&cache), ["a", "b"]);
        assert_eq!(cache.get("a").unwrap().tracks.len(), 3);
        cache.remove("a");
        assert_eq!(uuids(&cache), ["b"]);
        cache.clear();
        assert!(uuids(&cache).is_empty());
    }

    #[test]
    fn bounded_by_count() {
        let cache = PlaylistCache::default();
        for i in 0..MAX_PLAYLISTS + 5 {
            cache.put(&i.to_string(), page(&i.to_string(), 1));
        }
        let kept = uuids(&cache);
        assert_eq!(kept.len(), MAX_PLAYLISTS);
        assert_eq!(kept[0], (MAX_PLAYLISTS + 4).to_string());
    }

    #[test]
    fn bounded_by_tracks_keeping_the_latest() {
        let cache = PlaylistCache::default();
        cache.put("a", page("a", MAX_CACHED_TRACKS / 2));
        cache.put("b", page("b", MAX_CACHED_TRACKS / 2));
        assert_eq!(uuids(&cache), ["b", "a"]);
        cache.put("c", page("c", 1));
        assert_eq!(uuids(&cache), ["c", "b"]);
        // A playlist larger than the limit is still kept, alone.
        cache.put("huge", page("huge", MAX_CACHED_TRACKS + 1));
        assert_eq!(uuids(&cache), ["huge"]);
    }
}
