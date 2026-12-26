//! Checking plays that come from outside, another device (gitea#430) or a file (#346): plays from a broken clock or
//! with out-of-range ids are dropped, names cut, covers kept only on TIDAL's image hosts.

use std::collections::HashSet;

use super::{BATCH, PlayBatch, SyncPlay};
use crate::store::formats::PlayFormat;
use crate::tidal::models::{AlbumRef, AlbumSummary, ArtistRef, Track};

/// A received artist name is cut beyond this.
const MAX_ARTIST_CHARS: usize = 300;
const MAX_TITLE_CHARS: usize = 500;
const MAX_ARTISTS: usize = 50;
const MAX_URL_CHARS: usize = 500;
/// A play dated more than a day in the future is refused (a broken clock).
const FUTURE_MS: i64 = 24 * 3600 * 1000;

impl SyncPlay {
    /// `None` if the device, the date or the duration is impossible; names cut, the source cleaned.
    pub fn checked(self, now_ms: i64, is_uuid: impl Fn(&str) -> bool) -> Option<Self> {
        let valid = is_uuid(&self.device)
            && (0..=now_ms + FUTURE_MS).contains(&self.played_at)
            && self
                .duration
                .is_none_or(|d| (0..=7 * 24 * 3600).contains(&d))
            && self.track_id <= i64::MAX as u64
            && self.album_id.is_none_or(|id| id <= i64::MAX as u64)
            && self.artist_id.is_none_or(|id| id <= i64::MAX as u64);
        valid.then(|| Self {
            artist: self.artist.map(|a| cut(a, MAX_ARTIST_CHARS)),
            source: self.source.and_then(|s| s.sanitize(&is_uuid)),
            format: self.format.and_then(PlayFormat::sanitize),
            ..self
        })
    }
}

impl PlayBatch {
    /// A batch received from another device, checked: `None` if it is too large.
    pub fn received(self, now_ms: i64, is_uuid: impl Fn(&str) -> bool) -> Option<Self> {
        let max = self.plays.len();
        if max > BATCH || self.tracks.len() > max || self.albums.len() > max {
            return None;
        }
        Some(self.checked(now_ms, is_uuid))
    }

    /// Invalid plays are dropped (`SyncPlay::checked`), and so are the records no play uses. Also
    /// for a history read from a file (#346), which can be larger than a batch.
    pub fn checked(self, now_ms: i64, is_uuid: impl Fn(&str) -> bool) -> Self {
        let plays = self
            .plays
            .into_iter()
            .filter_map(|p| p.checked(now_ms, &is_uuid))
            .collect();
        Self { plays, ..self }.with_checked_records()
    }

    /// The records only, for plays already checked one by one.
    pub fn with_checked_records(self) -> Self {
        let wanted_tracks: HashSet<u64> = self.plays.iter().map(|p| p.track_id).collect();
        let wanted_albums: HashSet<u64> = self.plays.iter().filter_map(|p| p.album_id).collect();
        let tracks = self
            .tracks
            .into_iter()
            .filter(|t| {
                wanted_tracks.contains(&t.id.0)
                    && t.id.0 <= i64::MAX as u64
                    && t.album.id <= i64::MAX as u64
            })
            .map(sanitize_track)
            .collect();
        let albums = self
            .albums
            .into_iter()
            .filter(|a| wanted_albums.contains(&a.id) && a.id <= i64::MAX as u64)
            .map(sanitize_album)
            .collect();
        Self {
            plays: self.plays,
            tracks,
            albums,
        }
    }
}

fn cut(s: String, max: usize) -> String {
    if s.chars().count() <= max {
        s
    } else {
        s.chars().take(max).collect()
    }
}

fn sanitize_cover(url: Option<String>) -> Option<String> {
    let url = url?;
    let allowed = url.starts_with("https://resources.tidal.com/")
        || url.starts_with("https://images.tidal.com/");
    (allowed && url.len() <= MAX_URL_CHARS && !url.chars().any(char::is_control)).then_some(url)
}

fn sanitize_color(color: Option<String>) -> Option<String> {
    let color = color?;
    let hex = color.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| color.to_ascii_lowercase())
}

fn sanitize_artists(artists: Vec<ArtistRef>) -> Vec<ArtistRef> {
    artists
        .into_iter()
        .filter(|a| a.id <= i64::MAX as u64)
        .take(MAX_ARTISTS)
        .map(|a| ArtistRef {
            id: a.id,
            name: cut(a.name, MAX_ARTIST_CHARS),
        })
        .collect()
}

/// Metadata of a track received from another device: names cut, covers kept only on TIDAL's
/// image hosts.
pub fn sanitize_track(t: Track) -> Track {
    Track {
        id: t.id,
        title: cut(t.title, MAX_TITLE_CHARS),
        version: t.version.map(|v| cut(v, MAX_TITLE_CHARS)),
        duration: t.duration,
        artists: sanitize_artists(t.artists),
        album: AlbumRef {
            id: t.album.id,
            title: cut(t.album.title, MAX_TITLE_CHARS),
            cover_url: sanitize_cover(t.album.cover_url),
            cover_small_url: sanitize_cover(t.album.cover_small_url),
            cover_large_url: sanitize_cover(t.album.cover_large_url),
            color: sanitize_color(t.album.color),
        },
        explicit: t.explicit,
        ai: t.ai,
        hires: t.hires,
        isrc: t.isrc.map(|i| cut(i, 32)),
    }
}

fn sanitize_album(a: AlbumSummary) -> AlbumSummary {
    AlbumSummary {
        id: a.id,
        title: cut(a.title, MAX_TITLE_CHARS),
        artists: sanitize_artists(a.artists),
        cover_url: sanitize_cover(a.cover_url),
        cover_large_url: sanitize_cover(a.cover_large_url),
        color: sanitize_color(a.color),
        release_date: a.release_date.map(|d| cut(d, 32)),
        number_of_tracks: a.number_of_tracks,
        duration: a.duration,
        album_type: a.album_type.map(|t| cut(t, 32)),
        explicit: a.explicit,
        ai: a.ai,
        hires: a.hires,
    }
}
