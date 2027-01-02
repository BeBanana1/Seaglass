//! The tree Android Auto browses (#204, #549), without Android: media ids, the items sent to
//! the car, what a played id starts, the short-lived list cache and the typed errors. Tested on
//! the desktop; the glue that reads the lists and answers the car is in `android.rs`.

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::commands::catalog::{is_mix_id, is_uuid};
use crate::commands::settings::pins::Pin;
use crate::i18n::tr;
use crate::player::PlaySource;
use crate::tidal::models::{AlbumSummary, ArtistPage, MixSummary, SearchResults, Track};

/// Entries of a list sent to the car: Android Auto shows only a few hundred anyway, and the
/// list crosses JNI as JSON. Playing an entry still plays the whole list.
pub(super) const MAX_ITEMS: usize = 500;

/// Search result caps per section so the car screen stays scannable.
const SEARCH_TRACKS_MAX: usize = 25;
const SEARCH_ALBUMS_MAX: usize = 15;
const SEARCH_ARTISTS_MAX: usize = 10;
const SEARCH_PLAYLISTS_MAX: usize = 10;

/// How long a browsed list's track ids are kept for an immediate tap in the car.
const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const CACHE_MAX: usize = 16;

pub(super) const ROOT: &str = "root";
pub(super) const PINS: &str = "pins";
pub(super) const MIXES: &str = "mixes";
pub(super) const RECENT: &str = "recent";
#[cfg(target_os = "android")]
const SEARCH_CACHE_KEY: &str = "search";

/// A node of the tree, from a media id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Node {
    Root,
    Pins,
    Mixes,
    Recent,
    Pin(String),
    Mix(String),
    Album(u64),
    Playlist(String),
    Artist(u64),
}

/// What a played media id asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// The whole pin, shuffled.
    Shuffle(String),
    /// The pin's list, from this track.
    Track(String, u64),
    ShuffleMix(String),
    MixTrack(String, u64),
    ShuffleAlbum(u64),
    AlbumTrack(u64, u64),
    ShufflePlaylist(String),
    PlaylistTrack(String, u64),
    ShuffleArtist(u64),
    ArtistTrack(u64, u64),
    RecentTrack(u64),
    SearchTrack(u64),
}

impl Node {
    pub(super) fn parse(id: &str) -> Option<Self> {
        match id {
            ROOT => return Some(Self::Root),
            PINS => return Some(Self::Pins),
            MIXES => return Some(Self::Mixes),
            RECENT => return Some(Self::Recent),
            _ => {}
        }
        if let Some(key) = id.strip_prefix("pin/") {
            return valid_key(key).then(|| Self::Pin(key.to_owned()));
        }
        if let Some(mix_id) = id.strip_prefix("mix/") {
            return is_mix_id(mix_id).then(|| Self::Mix(mix_id.to_owned()));
        }
        if let Some(raw) = id.strip_prefix("album/") {
            return parse_positive_u64(raw).map(Self::Album);
        }
        if let Some(uuid) = id.strip_prefix("playlist/") {
            return is_uuid(uuid).then(|| Self::Playlist(uuid.to_ascii_lowercase()));
        }
        if let Some(raw) = id.strip_prefix("artist/") {
            return parse_positive_u64(raw).map(Self::Artist);
        }
        None
    }
}

impl Target {
    pub(super) fn parse(id: &str) -> Option<Self> {
        if let Some(key) = id.strip_prefix("shuffle/") {
            return valid_key(key).then(|| Self::Shuffle(key.to_owned()));
        }
        if let Some(mix_id) = id.strip_prefix("shuffle-mix/") {
            return is_mix_id(mix_id).then(|| Self::ShuffleMix(mix_id.to_owned()));
        }
        if let Some(raw) = id.strip_prefix("shuffle-album/") {
            return parse_positive_u64(raw).map(Self::ShuffleAlbum);
        }
        if let Some(uuid) = id.strip_prefix("shuffle-playlist/") {
            return is_uuid(uuid).then(|| Self::ShufflePlaylist(uuid.to_ascii_lowercase()));
        }
        if let Some(raw) = id.strip_prefix("shuffle-artist/") {
            return parse_positive_u64(raw).map(Self::ShuffleArtist);
        }
        if let Some(raw) = id.strip_prefix("recent-track/") {
            return parse_positive_u64(raw).map(Self::RecentTrack);
        }
        if let Some(raw) = id.strip_prefix("search-track/") {
            return parse_positive_u64(raw).map(Self::SearchTrack);
        }
        if let Some((key, tid)) = parse_pair(id, "track/") {
            return valid_key(key).then(|| Self::Track(key.to_owned(), tid));
        }
        if let Some((mix_id, tid)) = parse_pair(id, "mix-track/") {
            return is_mix_id(mix_id).then(|| Self::MixTrack(mix_id.to_owned(), tid));
        }
        if let Some((raw, tid)) = parse_pair(id, "album-track/") {
            return parse_positive_u64(raw).map(|album| Self::AlbumTrack(album, tid));
        }
        if let Some((uuid, tid)) = parse_pair(id, "playlist-track/") {
            return is_uuid(uuid).then(|| Self::PlaylistTrack(uuid.to_ascii_lowercase(), tid));
        }
        if let Some((raw, tid)) = parse_pair(id, "artist-track/") {
            return parse_positive_u64(raw).map(|artist| Self::ArtistTrack(artist, tid));
        }
        None
    }

    #[cfg(target_os = "android")]
    pub(super) fn cache_key(&self) -> String {
        match self {
            Self::Shuffle(key) | Self::Track(key, _) => format!("pin/{key}"),
            Self::ShuffleMix(id) | Self::MixTrack(id, _) => format!("mix/{id}"),
            Self::ShuffleAlbum(id) | Self::AlbumTrack(id, _) => format!("album/{id}"),
            Self::ShufflePlaylist(uuid) | Self::PlaylistTrack(uuid, _) => {
                format!("playlist/{uuid}")
            }
            Self::ShuffleArtist(id) | Self::ArtistTrack(id, _) => format!("artist/{id}"),
            Self::RecentTrack(_) => RECENT.to_owned(),
            Self::SearchTrack(_) => SEARCH_CACHE_KEY.to_owned(),
        }
    }

    #[cfg(test)]
    pub(super) fn key(&self) -> Option<&str> {
        match self {
            Self::Shuffle(key) | Self::Track(key, _) => Some(key),
            _ => None,
        }
    }
}

fn parse_pair<'a>(id: &'a str, prefix: &str) -> Option<(&'a str, u64)> {
    let (container, track) = id.strip_prefix(prefix)?.rsplit_once('/')?;
    let tid = parse_positive_u64(track)?;
    Some((container, tid))
}

fn parse_positive_u64(raw: &str) -> Option<u64> {
    raw.parse::<u64>().ok().filter(|&id| id > 0)
}

/// A pin key as `Pin::key` makes them: uuid, `album-<id>`, mix id, `liked-tracks`, `later`,
/// smart list. Only compared with the settings' pins afterwards.
fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Error categories mapped to Media3 `SessionError` codes on the Kotlin side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ErrorCode {
    Auth,
    Io,
    BadValue,
    Unknown,
}

impl ErrorCode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Io => "io",
            Self::BadValue => "badValue",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CarError {
    pub(super) code: ErrorCode,
    pub(super) message: String,
}

impl CarError {
    pub(super) fn auth(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Auth,
            message: message.into(),
        }
    }

    pub(super) fn io(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Io,
            message: message.into(),
        }
    }

    pub(super) fn bad_value(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::BadValue,
            message: message.into(),
        }
    }

    pub(super) fn unknown(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Unknown,
            message: message.into(),
        }
    }
}

/// Role of an item in Android Auto's tree, so Kotlin picks the right `MediaMetadata` type
/// and fallback vector icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum ItemKind {
    TabPins,
    TabMixes,
    TabRecent,
    Pin,
    Mix,
    Album,
    Artist,
    Playlist,
    Shuffle,
    Track,
}

/// An entry of the car's list (`MediaItem` on the Kotlin side).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    id: String,
    kind: ItemKind,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artwork_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<String>,
    browsable: bool,
    playable: bool,
}

fn tab_item(id: &str, kind: ItemKind, title: &str) -> Item {
    Item {
        id: id.into(),
        kind,
        title: title.into(),
        subtitle: None,
        album: None,
        artwork_url: None,
        group: None,
        browsable: true,
        playable: false,
    }
}

/// Root's children: Android Auto shows them as tabs (4 at most).
pub(super) fn root_items() -> Vec<Item> {
    vec![
        tab_item(PINS, ItemKind::TabPins, tr("Épingles", "Pins")),
        tab_item(MIXES, ItemKind::TabMixes, tr("Mixes", "Mixes")),
        tab_item(RECENT, ItemKind::TabRecent, tr("Récents", "Recent")),
    ]
}

pub(super) fn pin_items(pins: &[Pin]) -> Vec<Item> {
    pins.iter()
        .take(MAX_ITEMS)
        .map(|pin| Item {
            id: format!("pin/{}", pin.key()),
            kind: ItemKind::Pin,
            title: crate::commands::shortcuts::label(pin),
            subtitle: None,
            album: None,
            artwork_url: None,
            group: None,
            browsable: true,
            playable: false,
        })
        .collect()
}

pub(super) fn mix_items(mixes: &[MixSummary]) -> Vec<Item> {
    mixes
        .iter()
        .take(MAX_ITEMS)
        .map(|m| Item {
            id: format!("mix/{}", m.id),
            kind: ItemKind::Mix,
            title: m.title.clone(),
            subtitle: m.subtitle.clone().filter(|s| !s.is_empty()),
            album: None,
            artwork_url: m.image_url.clone(),
            group: None,
            browsable: true,
            playable: false,
        })
        .collect()
}

fn album_item(a: &AlbumSummary, group: Option<&str>) -> Item {
    let subtitle = (!a.artists.is_empty()).then(|| {
        a.artists
            .iter()
            .map(|ar| ar.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    });
    Item {
        id: format!("album/{}", a.id),
        kind: ItemKind::Album,
        title: a.title.clone(),
        subtitle,
        album: None,
        artwork_url: a.cover_url.clone(),
        group: group.map(str::to_owned),
        browsable: true,
        playable: false,
    }
}

fn playlist_item(uuid: &str, title: &str, image_url: Option<&str>, group: Option<&str>) -> Item {
    Item {
        id: format!("playlist/{uuid}"),
        kind: ItemKind::Playlist,
        title: title.to_owned(),
        subtitle: None,
        album: None,
        artwork_url: image_url.map(str::to_owned),
        group: group.map(str::to_owned),
        browsable: true,
        playable: false,
    }
}

fn artist_item(id: u64, name: &str, picture_url: Option<&str>, group: Option<&str>) -> Item {
    Item {
        id: format!("artist/{id}"),
        kind: ItemKind::Artist,
        title: name.to_owned(),
        subtitle: None,
        album: None,
        artwork_url: picture_url.map(str::to_owned),
        group: group.map(str::to_owned),
        browsable: true,
        playable: false,
    }
}

fn track_entry_item(id: String, t: &Track, group: Option<&str>) -> Item {
    let album = (!t.album.title.is_empty()).then(|| t.album.title.clone());
    Item {
        id,
        kind: ItemKind::Track,
        title: match &t.version {
            Some(v) if !v.is_empty() => format!("{} ({v})", t.title),
            _ => t.title.clone(),
        },
        subtitle: Some(
            t.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        album,
        artwork_url: t.album.cover_url.clone(),
        group: group.map(str::to_owned),
        browsable: false,
        playable: true,
    }
}

/// "Shuffle" followed by tracks for any browsable container. An empty list stays empty instead
/// of offering a broken "Shuffle" entry.
pub(super) fn container_track_items(
    shuffle_id: &str,
    track_prefix: &str,
    tracks: &[Track],
    group: Option<&str>,
    limit: usize,
) -> Vec<Item> {
    if tracks.is_empty() || limit == 0 {
        return Vec::new();
    }
    let shuffle = Item {
        id: shuffle_id.to_owned(),
        kind: ItemKind::Shuffle,
        title: tr("Lecture aléatoire", "Shuffle").into(),
        subtitle: None,
        album: None,
        artwork_url: None,
        group: group.map(str::to_owned),
        browsable: false,
        playable: true,
    };
    std::iter::once(shuffle)
        .chain(
            tracks
                .iter()
                .take(limit.saturating_sub(1))
                .map(|t| track_entry_item(format!("{track_prefix}/{}", t.id.0), t, group)),
        )
        .collect()
}

/// A pin's list: "Shuffle" first, then its tracks.
pub(super) fn track_items(key: &str, tracks: &[Track]) -> Vec<Item> {
    container_track_items(
        &format!("shuffle/{key}"),
        &format!("track/{key}"),
        tracks,
        None,
        MAX_ITEMS,
    )
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) fn mix_track_items(id: &str, tracks: &[Track]) -> Vec<Item> {
    container_track_items(
        &format!("shuffle-mix/{id}"),
        &format!("mix-track/{id}"),
        tracks,
        None,
        MAX_ITEMS,
    )
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) fn album_track_items(id: u64, tracks: &[Track]) -> Vec<Item> {
    container_track_items(
        &format!("shuffle-album/{id}"),
        &format!("album-track/{id}"),
        tracks,
        None,
        MAX_ITEMS,
    )
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) fn playlist_track_items(uuid: &str, tracks: &[Track]) -> Vec<Item> {
    container_track_items(
        &format!("shuffle-playlist/{uuid}"),
        &format!("playlist-track/{uuid}"),
        tracks,
        None,
        MAX_ITEMS,
    )
}

/// Recently played tab: grouped albums then tracks, capped at `MAX_ITEMS`.
pub(super) fn recent_items(albums: &[AlbumSummary], tracks: &[Track]) -> Vec<Item> {
    let albums_group = tr("Albums", "Albums");
    let tracks_group = tr("Titres", "Tracks");
    let mut out: Vec<Item> = albums
        .iter()
        .take(MAX_ITEMS)
        .map(|a| album_item(a, Some(albums_group)))
        .collect();
    let remaining = MAX_ITEMS.saturating_sub(out.len());
    out.extend(
        tracks
            .iter()
            .take(remaining)
            .map(|t| track_entry_item(format!("recent-track/{}", t.id.0), t, Some(tracks_group))),
    );
    out
}

/// Artist page: top tracks (with Shuffle) followed by albums and singles.
pub(super) fn artist_items(id: u64, page: &ArtistPage) -> Vec<Item> {
    let top_group = tr("Titres populaires", "Top tracks");
    let albums_group = tr("Albums", "Albums");
    let mut out = container_track_items(
        &format!("shuffle-artist/{id}"),
        &format!("artist-track/{id}"),
        &page.top_tracks,
        Some(top_group),
        MAX_ITEMS,
    );
    let remaining = MAX_ITEMS.saturating_sub(out.len());
    out.extend(
        page.albums
            .iter()
            .chain(page.singles.iter())
            .take(remaining)
            .map(|a| album_item(a, Some(albums_group))),
    );
    out
}

/// Search results for Android Auto, grouped by type and capped for readability on a car screen.
pub(super) fn search_items(results: &SearchResults) -> Vec<Item> {
    let tracks_group = tr("Titres", "Tracks");
    let albums_group = tr("Albums", "Albums");
    let artists_group = tr("Artistes", "Artists");
    let playlists_group = tr("Playlists", "Playlists");

    let mut out = Vec::new();
    out.extend(
        results
            .tracks
            .iter()
            .take(SEARCH_TRACKS_MAX)
            .map(|t| track_entry_item(format!("search-track/{}", t.id.0), t, Some(tracks_group))),
    );
    out.extend(
        results
            .albums
            .iter()
            .take(SEARCH_ALBUMS_MAX)
            .map(|a| album_item(a, Some(albums_group))),
    );
    out.extend(results.artists.iter().take(SEARCH_ARTISTS_MAX).map(|ar| {
        artist_item(
            ar.id,
            &ar.name,
            ar.picture_url.as_deref(),
            Some(artists_group),
        )
    }));
    out.extend(
        results
            .playlists
            .iter()
            .take(SEARCH_PLAYLISTS_MAX)
            .map(|p| {
                playlist_item(
                    &p.uuid,
                    &p.title,
                    p.image_url.as_deref(),
                    Some(playlists_group),
                )
            }),
    );
    out
}

/// Candidate action for voice playback (`playFromSearch`, #549), in priority order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(super) enum VoicePick {
    Tracks { ids: Vec<u64>, start: usize },
    Album { id: u64, title: String },
    Artist { id: u64, name: String },
}

fn normalized_key(text: &str) -> String {
    crate::text::words(&crate::text::fold(text))
}

/// Orders voice-search playback candidates (#549): exact artist or album name first (ignoring
/// case, accents and punctuation), then tracks (starting at an exact title match when present),
/// then first album and first artist as fallbacks.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(super) fn voice_candidates(query: &str, results: &SearchResults) -> Vec<VoicePick> {
    let needle = normalized_key(query);
    let mut out = Vec::new();
    let exact_artist = (!needle.is_empty())
        .then(|| {
            results
                .artists
                .iter()
                .find(|a| normalized_key(&a.name) == needle)
        })
        .flatten();
    if let Some(artist) = exact_artist {
        out.push(VoicePick::Artist {
            id: artist.id,
            name: artist.name.clone(),
        });
    }
    let exact_album = (!needle.is_empty())
        .then(|| {
            results
                .albums
                .iter()
                .find(|a| normalized_key(&a.title) == needle)
        })
        .flatten();
    if let Some(album) = exact_album {
        out.push(VoicePick::Album {
            id: album.id,
            title: album.title.clone(),
        });
    }
    if !results.tracks.is_empty() {
        let start = if needle.is_empty() {
            0
        } else {
            results
                .tracks
                .iter()
                .position(|t| normalized_key(&t.title) == needle)
                .unwrap_or(0)
        };
        out.push(VoicePick::Tracks {
            ids: results.tracks.iter().map(|t| t.id.0).collect(),
            start,
        });
    }
    if let Some(album) = results
        .albums
        .first()
        .filter(|a| exact_album.is_none_or(|e| e.id != a.id))
    {
        out.push(VoicePick::Album {
            id: album.id,
            title: album.title.clone(),
        });
    }
    if let Some(artist) = results
        .artists
        .first()
        .filter(|a| exact_artist.is_none_or(|e| e.id != a.id))
    {
        out.push(VoicePick::Artist {
            id: artist.id,
            name: artist.name.clone(),
        });
    }
    out
}

/// "Played from" of a pin, as `pinSource` in `src/lib/pins.ts`.
pub(super) fn source(pin: &Pin) -> PlaySource {
    let label = || crate::commands::shortcuts::label(pin);
    match pin {
        Pin::Playlist { uuid, .. } => PlaySource::Playlist {
            uuid: uuid.clone(),
            title: label(),
        },
        Pin::Album { id, .. } => PlaySource::Album {
            id: *id,
            title: label(),
        },
        Pin::Mix { id, .. } => PlaySource::Mix {
            id: id.clone(),
            title: label(),
        },
        Pin::LikedTracks => PlaySource::LikedTracks,
        Pin::Later => PlaySource::Later,
        Pin::Smart { list } => PlaySource::Smart { list: *list },
        Pin::CustomSmart { id, .. } => PlaySource::CustomSmart {
            id: id.clone(),
            title: label(),
        },
    }
}

/// Arguments of `Bridge.browseResult`: the items, or the typed error to show in the car.
pub(super) fn result_args(request: &str, result: Result<Vec<Item>, CarError>) -> serde_json::Value {
    match result {
        Ok(items) => serde_json::json!({ "request": request, "items": items }),
        Err(err) => serde_json::json!({
            "request": request,
            "error": err.message,
            "code": err.code.as_str(),
        }),
    }
}

/// Arguments of `Bridge.carSearchResult`: same shape as `result_args`.
pub(super) fn search_result_args(
    request: &str,
    result: Result<Vec<Item>, CarError>,
) -> serde_json::Value {
    result_args(request, result)
}

/// Arguments of `Bridge.carPlayResult`: confirmation or typed error.
pub(super) fn play_result_args(request: &str, result: Result<(), CarError>) -> serde_json::Value {
    match result {
        Ok(()) => serde_json::json!({ "request": request, "ok": true }),
        Err(err) => serde_json::json!({
            "request": request,
            "error": err.message,
            "code": err.code.as_str(),
        }),
    }
}

/// What `play_tracks` receives for a target: ids, start, shuffle. `None`: the track is no
/// longer in the list.
pub(super) fn play_args_ids(
    target: &Target,
    ids: &[u64],
) -> Option<(Vec<u64>, usize, Option<bool>)> {
    match target {
        Target::Shuffle(_)
        | Target::ShuffleMix(_)
        | Target::ShuffleAlbum(_)
        | Target::ShufflePlaylist(_)
        | Target::ShuffleArtist(_) => (!ids.is_empty()).then(|| (ids.to_vec(), 0, Some(true))),
        // Like a tap on a row: the shuffle mode stays as it is.
        Target::Track(_, id)
        | Target::MixTrack(_, id)
        | Target::AlbumTrack(_, id)
        | Target::PlaylistTrack(_, id)
        | Target::ArtistTrack(_, id)
        | Target::RecentTrack(id)
        | Target::SearchTrack(id) => {
            let start = ids.iter().position(|t| t == id)?;
            Some((ids.to_vec(), start, None))
        }
    }
}

pub(super) fn play_args(
    target: &Target,
    tracks: &[Track],
) -> Option<(Vec<u64>, usize, Option<bool>)> {
    let ids: Vec<u64> = tracks.iter().map(|t| t.id.0).collect();
    play_args_ids(target, &ids)
}

#[derive(Debug, Clone)]
pub(super) struct CachedList {
    key: String,
    ids: Vec<u64>,
    source: Option<PlaySource>,
    at: Instant,
}

impl CachedList {
    #[cfg(target_os = "android")]
    pub(super) fn key_starts_with(&self, prefix: &str) -> bool {
        self.key.starts_with(prefix)
    }

    #[cfg(target_os = "android")]
    pub(super) fn key_is(&self, key: &str) -> bool {
        self.key == key
    }
}

pub(super) fn cache_put(
    entries: &mut Vec<CachedList>,
    key: String,
    ids: Vec<u64>,
    source: Option<PlaySource>,
    now: Instant,
) {
    entries.retain(|e| e.key != key && now.saturating_duration_since(e.at) <= CACHE_TTL);
    entries.push(CachedList {
        key,
        ids,
        source,
        at: now,
    });
    if entries.len() > CACHE_MAX {
        let drop = entries.len() - CACHE_MAX;
        entries.drain(0..drop);
    }
}

pub(super) fn cache_get(
    entries: &mut Vec<CachedList>,
    key: &str,
    now: Instant,
) -> Option<(Vec<u64>, Option<PlaySource>)> {
    entries.retain(|e| now.saturating_duration_since(e.at) <= CACHE_TTL);
    entries
        .iter()
        .find(|e| e.key == key)
        .map(|e| (e.ids.clone(), e.source.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SmartList;
    use crate::tidal::models::{ArtistRef, ArtistSummary, PlaylistSummary};

    const UUID: &str = "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5b";

    fn track(id: u64, title: &str, version: Option<&str>) -> Track {
        track_with_album(id, title, version, "Album")
    }

    fn track_with_album(id: u64, title: &str, version: Option<&str>, album: &str) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "title": title,
            "version": version,
            "duration": 200,
            "artists": [{"id": 1, "name": "A"}, {"id": 2, "name": "B"}],
            "album": {"id": 9, "title": album, "coverUrl": "https://resources.tidal.com/c/320x320.jpg"},
            "explicit": false,
            "hires": false,
        }))
        .unwrap_or_else(|e| panic!("track fixture: {e}"))
    }

    fn album(id: u64, title: &str) -> AlbumSummary {
        AlbumSummary {
            id,
            title: title.into(),
            artists: vec![ArtistRef {
                id: 1,
                name: "Artist".into(),
            }],
            cover_url: Some("https://resources.tidal.com/a/320x320.jpg".into()),
            cover_large_url: None,
            color: None,
            release_date: None,
            number_of_tracks: None,
            duration: None,
            album_type: None,
            explicit: false,
            ai: false,
            hires: false,
        }
    }

    #[test]
    fn nodes_are_parsed() {
        assert_eq!(Node::parse("root"), Some(Node::Root));
        assert_eq!(Node::parse("pins"), Some(Node::Pins));
        assert_eq!(Node::parse("mixes"), Some(Node::Mixes));
        assert_eq!(Node::parse("recent"), Some(Node::Recent));
        assert_eq!(
            Node::parse(&format!("pin/{UUID}")),
            Some(Node::Pin(UUID.into()))
        );
        assert_eq!(
            Node::parse("pin/liked-tracks"),
            Some(Node::Pin("liked-tracks".into()))
        );
        assert_eq!(
            Node::parse("mix/01636e04b6e9ec28485f7d0372b7f3"),
            Some(Node::Mix("01636e04b6e9ec28485f7d0372b7f3".into()))
        );
        assert_eq!(Node::parse("album/42"), Some(Node::Album(42)));
        assert_eq!(Node::parse("artist/7"), Some(Node::Artist(7)));
        assert_eq!(
            Node::parse(&format!("playlist/{UUID}")),
            Some(Node::Playlist(UUID.into()))
        );
        for bad in [
            "",
            "pin/",
            "pin/../x",
            "pin/a b",
            "mix/",
            "mix/a-b",
            "album/0",
            "album/x",
            "artist/0",
            "playlist/not-a-uuid",
            "track/later/1",
            "other",
        ] {
            assert_eq!(Node::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn targets_are_parsed() {
        assert_eq!(
            Target::parse("shuffle/later"),
            Some(Target::Shuffle("later".into()))
        );
        assert_eq!(
            Target::parse(&format!("track/{UUID}/97320484")),
            Some(Target::Track(UUID.into(), 97_320_484))
        );
        assert_eq!(
            Target::parse("shuffle-mix/0abc"),
            Some(Target::ShuffleMix("0abc".into()))
        );
        assert_eq!(
            Target::parse("mix-track/0abc/12"),
            Some(Target::MixTrack("0abc".into(), 12))
        );
        assert_eq!(
            Target::parse("shuffle-album/42"),
            Some(Target::ShuffleAlbum(42))
        );
        assert_eq!(
            Target::parse("album-track/42/9"),
            Some(Target::AlbumTrack(42, 9))
        );
        assert_eq!(
            Target::parse(&format!("shuffle-playlist/{UUID}")),
            Some(Target::ShufflePlaylist(UUID.into()))
        );
        assert_eq!(
            Target::parse(&format!("playlist-track/{UUID}/9")),
            Some(Target::PlaylistTrack(UUID.into(), 9))
        );
        assert_eq!(
            Target::parse("shuffle-artist/7"),
            Some(Target::ShuffleArtist(7))
        );
        assert_eq!(
            Target::parse("artist-track/7/9"),
            Some(Target::ArtistTrack(7, 9))
        );
        assert_eq!(
            Target::parse("recent-track/15"),
            Some(Target::RecentTrack(15))
        );
        assert_eq!(
            Target::parse("search-track/22"),
            Some(Target::SearchTrack(22))
        );
        assert_eq!(
            Target::parse("shuffle/later").and_then(|t| t.key().map(str::to_owned)),
            Some("later".into())
        );
        assert_eq!(
            Target::parse(&format!("track/{UUID}/1")).and_then(|t| t.key().map(str::to_owned)),
            Some(UUID.into())
        );
        for bad in [
            "shuffle/",
            "track/later",
            "track/later/x",
            "track//1",
            "track/a/b/1",
            "pin/later",
            "track/later/-1",
            "album-track/0/1",
            "album-track/1/0",
            "mix-track/a-b/1",
            "recent-track/0",
            "search-track/abc",
        ] {
            assert_eq!(Target::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn root_has_three_tabs() {
        let items = root_items();
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["pins", "mixes", "recent"]);
        assert_eq!(items[0].kind, ItemKind::TabPins);
        assert_eq!(items[1].kind, ItemKind::TabMixes);
        assert_eq!(items[2].kind, ItemKind::TabRecent);
        for item in &items {
            assert!(item.browsable && !item.playable);
            assert!(Node::parse(&item.id).is_some(), "{}", item.id);
        }
    }

    #[test]
    fn pins_become_browsable_entries() {
        let pins = [
            Pin::Playlist {
                uuid: UUID.into(),
                title: "Soir".into(),
            },
            Pin::LikedTracks,
            Pin::Smart {
                list: SmartList::OnRepeat,
            },
            Pin::Album {
                id: 42,
                title: "Discovery".into(),
            },
        ];
        let items = pin_items(&pins);
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                format!("pin/{UUID}").as_str(),
                "pin/liked-tracks",
                "pin/smart-on-repeat",
                "pin/album-42"
            ]
        );
        assert_eq!(items[0].title, "Soir");
        assert!(items.iter().all(|i| i.kind == ItemKind::Pin));
        assert!(items.iter().all(|i| i.browsable && !i.playable));
        for item in &items {
            assert!(Node::parse(&item.id).is_some(), "{}", item.id);
        }
    }

    #[test]
    fn mixes_recent_artist_and_search_round_trip() {
        let mixes = [MixSummary {
            id: "0abc".into(),
            title: "My Mix 1".into(),
            subtitle: Some("Daft Punk, Air".into()),
            image_url: None,
            mix_type: None,
        }];
        let mix_list = mix_items(&mixes);
        assert_eq!(mix_list[0].kind, ItemKind::Mix);
        assert_eq!(Node::parse(&mix_list[0].id), Some(Node::Mix("0abc".into())));
        let mix_tracks = mix_track_items("0abc", &[track(5, "Time", None)]);
        assert_eq!(
            Target::parse(&mix_tracks[0].id),
            Some(Target::ShuffleMix("0abc".into()))
        );
        assert_eq!(
            Target::parse(&mix_tracks[1].id),
            Some(Target::MixTrack("0abc".into(), 5))
        );
        let album_tracks = album_track_items(42, &[track(5, "Time", None)]);
        assert_eq!(
            Target::parse(&album_tracks[1].id),
            Some(Target::AlbumTrack(42, 5))
        );
        let playlist_tracks = playlist_track_items(UUID, &[track(5, "Time", None)]);
        assert_eq!(
            Target::parse(&playlist_tracks[1].id),
            Some(Target::PlaylistTrack(UUID.into(), 5))
        );

        let recent = recent_items(&[album(42, "Discovery")], &[track(5, "Time", None)]);
        assert_eq!(recent.len(), 2);
        assert_eq!(Node::parse(&recent[0].id), Some(Node::Album(42)));
        assert_eq!(Target::parse(&recent[1].id), Some(Target::RecentTrack(5)));
        assert!(recent[0].group.is_some() && recent[1].group.is_some());

        let artist = ArtistPage {
            artist: ArtistSummary {
                id: 7,
                name: "Artist".into(),
                picture_url: None,
            },
            top_tracks: vec![track(9, "Hit", None)],
            albums: vec![album(42, "Discovery")],
            singles: vec![album(43, "Single")],
        };
        let artist_list = artist_items(7, &artist);
        assert_eq!(artist_list.len(), 4);
        assert_eq!(
            Target::parse(&artist_list[0].id),
            Some(Target::ShuffleArtist(7))
        );
        assert_eq!(
            Target::parse(&artist_list[1].id),
            Some(Target::ArtistTrack(7, 9))
        );
        assert_eq!(Node::parse(&artist_list[2].id), Some(Node::Album(42)));
        assert_eq!(Node::parse(&artist_list[3].id), Some(Node::Album(43)));

        let search = SearchResults {
            tracks: vec![track(11, "Found", None)],
            albums: vec![album(42, "Discovery")],
            artists: vec![ArtistSummary {
                id: 7,
                name: "Artist".into(),
                picture_url: None,
            }],
            playlists: vec![PlaylistSummary {
                uuid: UUID.into(),
                title: "Playlist".into(),
                description: None,
                image_url: None,
                number_of_tracks: None,
                duration: None,
                editorial: false,
                mine: true,
            }],
        };
        let search_list = search_items(&search);
        assert_eq!(search_list.len(), 4);
        assert_eq!(
            Target::parse(&search_list[0].id),
            Some(Target::SearchTrack(11))
        );
        assert_eq!(Node::parse(&search_list[1].id), Some(Node::Album(42)));
        assert_eq!(Node::parse(&search_list[2].id), Some(Node::Artist(7)));
        assert_eq!(
            Node::parse(&search_list[3].id),
            Some(Node::Playlist(UUID.into()))
        );
        assert!(search_list.iter().all(|i| i.group.is_some()));
    }

    #[test]
    fn voice_candidates_prefer_exact_artist_and_album_matches() {
        let results = SearchResults {
            tracks: vec![track(1, "Something", None), track(2, "Discovery", None)],
            albums: vec![album(40, "Other"), album(42, "Discovery")],
            artists: vec![
                ArtistSummary {
                    id: 7,
                    name: "Other Artist".into(),
                    picture_url: None,
                },
                ArtistSummary {
                    id: 9,
                    name: "Café Tacvba".into(),
                    picture_url: None,
                },
            ],
            playlists: Vec::new(),
        };

        // Exact artist match ignores case and accents.
        assert_eq!(
            voice_candidates("cafe tacvba", &results),
            vec![
                VoicePick::Artist {
                    id: 9,
                    name: "Café Tacvba".into()
                },
                VoicePick::Tracks {
                    ids: vec![1, 2],
                    start: 0
                },
                VoicePick::Album {
                    id: 40,
                    title: "Other".into()
                },
                VoicePick::Artist {
                    id: 7,
                    name: "Other Artist".into()
                },
            ]
        );

        // Exact album match beats tracks, and tracks start on the exact title match.
        assert_eq!(
            voice_candidates("discovery", &results),
            vec![
                VoicePick::Album {
                    id: 42,
                    title: "Discovery".into()
                },
                VoicePick::Tracks {
                    ids: vec![1, 2],
                    start: 1
                },
                VoicePick::Album {
                    id: 40,
                    title: "Other".into()
                },
                VoicePick::Artist {
                    id: 7,
                    name: "Other Artist".into()
                },
            ]
        );

        // No exact match: tracks from 0, then first album, then first artist.
        assert_eq!(
            voice_candidates("random query", &results),
            vec![
                VoicePick::Tracks {
                    ids: vec![1, 2],
                    start: 0
                },
                VoicePick::Album {
                    id: 40,
                    title: "Other".into()
                },
                VoicePick::Artist {
                    id: 7,
                    name: "Other Artist".into()
                },
            ]
        );
    }

    #[test]
    fn a_pin_lists_shuffle_then_its_tracks() {
        let tracks = [
            track(5, "Time", None),
            track_with_album(7, "Money", Some("Remastered"), ""),
        ];
        let items = track_items("later", &tracks);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].id, "shuffle/later");
        assert_eq!(items[0].kind, ItemKind::Shuffle);
        assert_eq!(items[1].id, "track/later/5");
        assert_eq!(items[1].kind, ItemKind::Track);
        assert_eq!(items[1].subtitle.as_deref(), Some("A, B"));
        assert_eq!(items[1].album.as_deref(), Some("Album"));
        assert_eq!(
            items[1].artwork_url.as_deref(),
            Some("https://resources.tidal.com/c/320x320.jpg")
        );
        assert_eq!(items[2].title, "Money (Remastered)");
        assert_eq!(items[2].album, None);
        assert!(items.iter().all(|i| i.playable && !i.browsable));
        for item in &items {
            assert!(Target::parse(&item.id).is_some(), "{}", item.id);
        }
    }

    #[test]
    fn empty_pin_has_no_shuffle_entry() {
        assert!(track_items("later", &[]).is_empty());
    }

    #[test]
    fn long_lists_are_cut_for_the_car() {
        let tracks: Vec<Track> = (0..800).map(|i| track(i, "T", None)).collect();
        assert_eq!(track_items("later", &tracks).len(), MAX_ITEMS);
    }

    #[test]
    fn playing_starts_at_the_chosen_track() {
        let tracks = [
            track(5, "a", None),
            track(7, "b", None),
            track(9, "c", None),
        ];
        assert_eq!(
            play_args(&Target::Track("later".into(), 7), &tracks),
            Some((vec![5, 7, 9], 1, None))
        );
        assert_eq!(
            play_args(&Target::Shuffle("later".into()), &tracks),
            Some((vec![5, 7, 9], 0, Some(true)))
        );
        assert_eq!(
            play_args(&Target::RecentTrack(9), &tracks),
            Some((vec![5, 7, 9], 2, None))
        );
        assert_eq!(
            play_args(&Target::SearchTrack(5), &tracks),
            Some((vec![5, 7, 9], 0, None))
        );
        assert_eq!(play_args(&Target::Track("later".into(), 8), &tracks), None);
        assert_eq!(play_args(&Target::Shuffle("later".into()), &[]), None);
    }

    #[test]
    fn list_cache_expires_updates_and_evicts() {
        let mut cache = Vec::new();
        let t0 = Instant::now();
        let src = Some(PlaySource::Later);
        cache_put(&mut cache, "pin/a".into(), vec![1, 2], src.clone(), t0);
        assert_eq!(
            cache_get(&mut cache, "pin/a", t0 + Duration::from_secs(60)),
            Some((vec![1, 2], src.clone()))
        );
        cache_put(
            &mut cache,
            "pin/a".into(),
            vec![3, 4],
            None,
            t0 + Duration::from_secs(10),
        );
        assert_eq!(cache.len(), 1);
        assert_eq!(
            cache_get(&mut cache, "pin/a", t0 + Duration::from_secs(20)),
            Some((vec![3, 4], None))
        );
        assert_eq!(
            cache_get(
                &mut cache,
                "pin/a",
                t0 + CACHE_TTL + Duration::from_secs(11)
            ),
            None
        );
        assert!(cache.is_empty());

        let t1 = t0 + CACHE_TTL + Duration::from_secs(20);
        for i in 0..(CACHE_MAX + 2) {
            cache_put(&mut cache, format!("k{i}"), vec![i as u64], None, t1);
        }
        assert_eq!(cache.len(), CACHE_MAX);
        assert_eq!(cache_get(&mut cache, "k0", t1), None);
        assert_eq!(cache_get(&mut cache, "k1", t1), None);
        assert_eq!(cache_get(&mut cache, "k2", t1), Some((vec![2], None)));
    }

    #[test]
    fn sources_follow_the_pin() {
        assert_eq!(source(&Pin::LikedTracks), PlaySource::LikedTracks);
        assert_eq!(
            source(&Pin::Mix {
                id: "0abc".into(),
                title: String::new()
            }),
            PlaySource::Mix {
                id: "0abc".into(),
                title: "Mix".into()
            }
        );
        assert_eq!(
            source(&Pin::Album {
                id: 42,
                title: "Discovery".into()
            }),
            PlaySource::Album {
                id: 42,
                title: "Discovery".into()
            }
        );
        let pin = Pin::Playlist {
            uuid: UUID.into(),
            title: "Soir".into(),
        };
        assert!(source(&pin).sanitize(|_| true).is_some());
    }

    #[test]
    fn results_carry_items_or_a_typed_error() {
        let ok = result_args("3", Ok(root_items()));
        assert_eq!(ok["request"], "3");
        assert_eq!(ok["items"][0]["id"], "pins");
        assert_eq!(ok["items"][0]["kind"], "tabPins");
        assert_eq!(ok["items"][0]["browsable"], true);
        assert!(ok["items"][0].get("subtitle").is_none());

        assert_eq!(
            search_result_args("4", Err(CarError::auth("sign in"))),
            serde_json::json!({ "request": "4", "error": "sign in", "code": "auth" })
        );
        assert_eq!(
            result_args("5", Err(CarError::io("offline"))),
            serde_json::json!({ "request": "5", "error": "offline", "code": "io" })
        );
        assert_eq!(
            result_args("6", Err(CarError::bad_value("missing"))),
            serde_json::json!({ "request": "6", "error": "missing", "code": "badValue" })
        );
        assert_eq!(
            result_args("7", Err(CarError::unknown("empty"))),
            serde_json::json!({ "request": "7", "error": "empty", "code": "unknown" })
        );

        assert_eq!(
            play_result_args("8", Ok(())),
            serde_json::json!({ "request": "8", "ok": true })
        );
        assert_eq!(
            play_result_args("9", Err(CarError::auth("sign in"))),
            serde_json::json!({ "request": "9", "error": "sign in", "code": "auth" })
        );
    }
}
