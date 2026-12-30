//! Raw JSON formats of the API (v1 and the v2 home feed) and their conversion into
//! `models`. Nothing in this file leaves the `tidal` module.

use serde::Deserialize;

use super::date::timestamp_ms;
use super::e2e::images;
use super::models::{
    AlbumRef, AlbumSummary, ArtistRef, ArtistSummary, CoverSizes, PlaylistSummary, Track,
    TrackEntry, TrackId,
};

pub(super) const IMAGE_URL: &str = "https://resources.tidal.com/images";

/// Image URL from a resource id (`a-b-c` → `a/b/c/<size>.jpg`).
pub(super) fn image_url(id: &str, size: u32) -> String {
    let images = images();
    format!("{images}/{}/{size}x{size}.jpg", id.replace('-', "/"))
}

/// Same image in another size, for a URL built by `image_url` at 320.
pub(super) fn resized(url: &str, size: u32) -> Option<String> {
    resized_from(url, 320, size)
}

/// Same image in another size, for a URL built by `image_url` at `from`.
pub(super) fn resized_from(url: &str, from: u32, to: u32) -> Option<String> {
    let base = url.strip_suffix(&format!("/{from}x{from}.jpg"))?;
    is_resource(base).then(|| format!("{base}/{to}x{to}.jpg"))
}

/// Cover to show alone and enlarged (#494), from its URL at any size; `None` if it is not one of
/// TIDAL's images.
pub fn cover_sizes(url: &str) -> Option<CoverSizes> {
    let (base, file) = url.rsplit_once('/')?;
    (file.ends_with(".jpg") && is_resource(base)).then(|| CoverSizes {
        large_url: format!("{base}/1280x1280.jpg"),
        original_url: format!("{base}/origin.jpg"),
    })
}

/// `base`: URL of an image without its size.
fn is_resource(base: &str) -> bool {
    let under = |images| {
        base.strip_prefix(images)
            .is_some_and(|id| id.starts_with('/'))
    };
    // TIDAL's own address too under `e2e`: only the text of the URL changes, nothing is requested.
    under(images()) || under(IMAGE_URL)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawPage<T> {
    pub items: Vec<T>,
    pub total_number_of_items: Option<u32>,
}

/// Favorites entry: `{ "created": …, "item": … }` (`created` = date of the like).
#[derive(Deserialize)]
pub(super) struct RawFavorite<T> {
    pub created: Option<String>,
    pub item: T,
}

/// Entry of `playlistsAndFavoritePlaylists`: `{ "type": …, "playlist": … }`.
#[derive(Deserialize)]
pub(super) struct RawPlaylistEntry {
    pub playlist: RawPlaylist,
}

#[derive(Deserialize)]
pub(super) struct RawSearch {
    #[serde(default = "RawPage::empty")]
    pub tracks: RawPage<RawTrack>,
    #[serde(default = "RawPage::empty")]
    pub albums: RawPage<RawAlbumFull>,
    #[serde(default = "RawPage::empty")]
    pub artists: RawPage<RawArtistFull>,
    #[serde(default = "RawPage::empty")]
    pub playlists: RawPage<RawPlaylist>,
}

impl<T> RawPage<T> {
    pub(super) fn empty() -> Self {
        Self {
            items: Vec::new(),
            total_number_of_items: Some(0),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawTrack {
    id: u64,
    title: String,
    version: Option<String>,
    duration: u32,
    #[serde(default)]
    explicit: bool,
    /// AI-generated music according to the service (gitea#369, undocumented field seen on
    /// 2026-11-12).
    ai: Option<bool>,
    #[serde(default)]
    artists: Vec<RawArtist>,
    /// Absent in some feeds (home tracks): these tracks are ignored.
    album: Option<RawAlbum>,
    media_metadata: Option<RawMediaMetadata>,
    /// Date added, only present in `playlists/{uuid}/tracks` (checked).
    date_added: Option<String>,
    isrc: Option<String>,
    stream_ready: Option<bool>,
    allow_streaming: Option<bool>,
}

#[derive(Deserialize)]
pub(super) struct RawArtist {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAlbum {
    id: u64,
    title: String,
    cover: Option<String>,
    vibrant_color: Option<String>,
}

#[derive(Deserialize)]
struct RawMediaMetadata {
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawAlbumFull {
    pub id: u64,
    pub title: String,
    pub cover: Option<String>,
    vibrant_color: Option<String>,
    #[serde(default)]
    pub artists: Vec<RawArtist>,
    pub release_date: Option<String>,
    pub number_of_tracks: Option<u32>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub explicit: bool,
    ai: Option<bool>,
    media_metadata: Option<RawMediaMetadata>,
    pub duration: Option<u32>,
    pub copyright: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct RawArtistFull {
    pub id: u64,
    pub name: String,
    pub picture: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawPlaylist {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub square_image: Option<String>,
    pub number_of_tracks: Option<u32>,
    pub duration: Option<u32>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub creator: Option<RawCreator>,
}

#[derive(Deserialize)]
pub(super) struct RawCreator {
    pub id: Option<u64>,
}

/// Row of the v2 home feed: `{ "type", "moduleId", "title", "items": [{ "type", "data" }] }`.
#[derive(Deserialize)]
pub(super) struct RawHomeRow {
    /// Stable id of the module (`YOUR_FAVORITE_ARTISTS`, `BECAUSE_YOU_LISTENED_TO_ALBUM`…),
    /// independent of the language and of the row's content.
    #[serde(rename = "moduleId")]
    pub module_id: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub items: Vec<RawHomeItem>,
}

#[derive(Deserialize)]
pub(super) struct RawHomeItem {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

#[derive(Deserialize)]
pub(super) struct RawHome {
    #[serde(default)]
    pub items: Vec<RawHomeRow>,
    /// `{cursor}`: to pass back as `cursor=` for the next page; `null` on the last one
    /// (gitea#207: two pages seen on 2026-11-05).
    pub page: Option<RawHomePage>,
}

#[derive(Deserialize)]
pub(super) struct RawHomePage {
    pub cursor: Option<String>,
}

/// Keeps only a `#rrggbb` color: the value goes into the CSS as is.
fn hex_color(color: Option<String>) -> Option<String> {
    color.filter(|c| {
        c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
    })
}

fn has_hires(meta: Option<&RawMediaMetadata>) -> bool {
    meta.is_some_and(|m| m.tags.iter().any(|t| t == "HIRES_LOSSLESS"))
}

fn artist_refs(artists: Vec<RawArtist>) -> Vec<ArtistRef> {
    artists
        .into_iter()
        .map(|a| ArtistRef {
            id: a.id,
            name: a.name,
        })
        .collect()
}

impl RawTrack {
    pub(super) fn into_track(self) -> Option<Track> {
        let album = self.album?;
        Some(Track {
            id: TrackId(self.id),
            title: self.title,
            version: self.version,
            duration: self.duration,
            artists: artist_refs(self.artists),
            album: AlbumRef {
                id: album.id,
                title: album.title,
                cover_url: album.cover.as_deref().map(|c| image_url(c, 320)),
                cover_small_url: album.cover.as_deref().map(|c| image_url(c, 160)),
                cover_large_url: album.cover.as_deref().map(|c| image_url(c, 640)),
                color: hex_color(album.vibrant_color),
            },
            explicit: self.explicit,
            ai: self.ai.unwrap_or(false),
            hires: has_hires(self.media_metadata.as_ref()),
            isrc: self.isrc.filter(|i| !i.is_empty()),
        })
    }

    /// Availability tags (`mediaMetadata.tags`).
    pub(super) fn tags(&self) -> Vec<String> {
        self.media_metadata
            .as_ref()
            .map(|m| m.tags.clone())
            .unwrap_or_default()
    }

    pub(super) fn track_id(&self) -> TrackId {
        TrackId(self.id)
    }

    /// Streamable (`false` only if the API says so explicitly).
    pub(super) fn streamable(&self) -> bool {
        self.stream_ready != Some(false) && self.allow_streaming != Some(false)
    }
}

pub(super) fn tracks(raw: Vec<RawTrack>) -> Vec<Track> {
    raw.into_iter().filter_map(RawTrack::into_track).collect()
}

/// Playlist tracks, with their `dateAdded`.
pub(super) fn playlist_entries(raw: Vec<RawTrack>) -> Vec<TrackEntry> {
    raw.into_iter()
        .filter_map(|t| {
            let added_at = t.date_added.as_deref().and_then(timestamp_ms);
            t.into_track().map(|track| TrackEntry { track, added_at })
        })
        .collect()
}

/// Favorite tracks, with the date of the like (`created`).
pub(super) fn favorite_entries(raw: Vec<RawFavorite<RawTrack>>) -> Vec<TrackEntry> {
    raw.into_iter()
        .filter_map(|f| {
            let added_at = f.created.as_deref().and_then(timestamp_ms);
            f.item
                .into_track()
                .map(|track| TrackEntry { track, added_at })
        })
        .collect()
}

impl From<RawAlbumFull> for AlbumSummary {
    fn from(raw: RawAlbumFull) -> Self {
        AlbumSummary {
            id: raw.id,
            title: raw.title,
            artists: artist_refs(raw.artists),
            cover_url: raw.cover.as_deref().map(|c| image_url(c, 320)),
            cover_large_url: raw.cover.as_deref().map(|c| image_url(c, 640)),
            color: hex_color(raw.vibrant_color),
            release_date: raw.release_date,
            number_of_tracks: raw.number_of_tracks,
            duration: raw.duration,
            album_type: raw.kind,
            explicit: raw.explicit,
            ai: raw.ai.unwrap_or(false),
            hires: has_hires(raw.media_metadata.as_ref()),
        }
    }
}

impl From<RawArtistFull> for ArtistSummary {
    fn from(raw: RawArtistFull) -> Self {
        ArtistSummary {
            id: raw.id,
            name: raw.name,
            picture_url: raw.picture.as_deref().map(|p| image_url(p, 320)),
        }
    }
}

impl RawPlaylist {
    /// `user_id`: signed-in user, to flag their own playlists.
    pub(super) fn into_summary(self, user_id: Option<u64>) -> PlaylistSummary {
        let creator = self.creator.and_then(|c| c.id);
        PlaylistSummary {
            uuid: self.uuid,
            title: self.title,
            description: self.description.filter(|d| !d.trim().is_empty()),
            image_url: self.square_image.as_deref().map(|i| image_url(i, 320)),
            number_of_tracks: self.number_of_tracks,
            duration: self.duration,
            editorial: self.kind.as_deref() == Some("EDITORIAL"),
            mine: creator.is_some() && creator == user_id,
        }
    }
}

/// Response of `tracks/{id}/lyrics` (`subtitles` in LRC format, `lyrics` as plain text).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawLyrics {
    pub lyrics_provider: Option<String>,
    #[serde(default)]
    pub is_right_to_left: bool,
    pub lyrics: Option<String>,
    pub subtitles: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_url_from_resource_id() {
        assert_eq!(
            image_url("3f5f9e03-c58c-4053", 320),
            format!("{}/3f5f9e03/c58c/4053/320x320.jpg", images())
        );
        #[cfg(not(feature = "e2e"))]
        assert_eq!(images(), "https://resources.tidal.com/images");
    }

    #[test]
    fn only_hex_colors_are_kept() {
        assert_eq!(
            hex_color(Some("#4f95b0".into())).as_deref(),
            Some("#4f95b0")
        );
        assert_eq!(hex_color(Some("red;}body{".into())), None);
        assert_eq!(hex_color(Some("#4f95b".into())), None);
        assert_eq!(hex_color(None), None);
    }

    #[test]
    fn album_duration_is_kept_and_optional_in_older_copies() {
        let raw: RawAlbumFull =
            serde_json::from_str(r#"{"id":1,"title":"a","artists":[],"duration":2580}"#).unwrap();
        let album = AlbumSummary::from(raw);
        assert_eq!(album.duration, Some(2_580));
        // Library copy written before the field existed (#369).
        let mut json = serde_json::to_value(&album).unwrap();
        json.as_object_mut().unwrap().remove("duration");
        let old: AlbumSummary = serde_json::from_value(json).unwrap();
        assert_eq!(old.duration, None);
    }

    #[test]
    fn track_without_album_is_skipped() {
        let raw: Vec<RawTrack> = serde_json::from_str(
            r#"[{"id":1,"title":"a","duration":10,"artists":[]},
                {"id":2,"title":"b","duration":10,"artists":[],"album":{"id":3,"title":"c","cover":null}}]"#,
        )
        .unwrap();
        let t = tracks(raw);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].id, TrackId(2));
    }

    /// `ai` true, false, `null` or absent (gitea#369): only `true` marks the track.
    #[test]
    fn ai_flag_is_read() {
        let raw: Vec<RawTrack> = serde_json::from_str(
            r#"[{"id":1,"title":"a","duration":10,"ai":true,"album":{"id":3,"title":"c"}},
                {"id":2,"title":"b","duration":10,"ai":false,"album":{"id":3,"title":"c"}},
                {"id":3,"title":"c","duration":10,"ai":null,"album":{"id":3,"title":"c"}},
                {"id":4,"title":"d","duration":10,"album":{"id":3,"title":"c"}}]"#,
        )
        .unwrap();
        let ai: Vec<bool> = tracks(raw).iter().map(|t| t.ai).collect();
        assert_eq!(ai, [true, false, false, false]);
        let album: RawAlbumFull =
            serde_json::from_str(r#"{"id":1,"title":"a","ai":true}"#).unwrap();
        assert!(AlbumSummary::from(album).ai);
    }

    #[test]
    fn album_cover_in_three_sizes() {
        let raw: RawTrack = serde_json::from_str(
            r#"{"id":1,"title":"a","duration":10,"album":{"id":3,"title":"c","cover":"ab-cd"}}"#,
        )
        .unwrap();
        let album = raw.into_track().unwrap().album;
        let url = |n| Some(format!("{}/ab/cd/{n}x{n}.jpg", images()));
        assert_eq!(album.cover_small_url, url(160));
        assert_eq!(album.cover_url, url(320));
        assert_eq!(album.cover_large_url, url(640));
    }

    #[test]
    fn stored_album_ref_without_sizes_is_read() {
        // Track saved in SQLite before gitea#89: only the 320 cover exists.
        let url = |n| format!("https://resources.tidal.com/images/ab/cd/{n}x{n}.jpg");
        let json = format!(
            r#"{{"id":3,"title":"c","coverUrl":"{}","color":null}}"#,
            url(320)
        );
        let album: AlbumRef = serde_json::from_str(&json).unwrap();
        assert_eq!(album.cover_small_url, Some(url(160)));
        assert_eq!(album.cover_large_url, Some(url(640)));

        // URL of another format: nothing is guessed.
        let album: AlbumRef =
            serde_json::from_str(r#"{"id":3,"title":"c","coverUrl":"https://x/y.jpg"}"#).unwrap();
        assert_eq!(album.cover_small_url, None);
        assert_eq!(album.cover_large_url, None);

        // Lossless round trip.
        let back: AlbumRef = serde_json::from_value(serde_json::to_value(&album).unwrap()).unwrap();
        assert_eq!(back, album);
    }

    #[test]
    fn entries_keep_their_date() {
        let raw: Vec<RawTrack> = serde_json::from_str(
            r#"[{"id":1,"title":"a","duration":10,"album":{"id":3,"title":"c"},
                 "dateAdded":"1970-01-01T00:00:01.000+0000"},
                {"id":2,"title":"b","duration":10,"album":{"id":3,"title":"c"},"dateAdded":"?"}]"#,
        )
        .unwrap();
        let e = playlist_entries(raw);
        assert_eq!(e[0].added_at, Some(1000));
        assert_eq!(e[1].added_at, None);

        let fav: Vec<RawFavorite<RawTrack>> = serde_json::from_str(
            r#"[{"created":"1970-01-01T00:00:02.000+0000",
                 "item":{"id":1,"title":"a","duration":10,"album":{"id":3,"title":"c"}}}]"#,
        )
        .unwrap();
        assert_eq!(favorite_entries(fav)[0].added_at, Some(2000));
    }

    /// `TrackEntry` is serialized flat: the UI reads it as a `Track`.
    #[test]
    fn entry_is_flat() {
        let raw: Vec<RawTrack> = serde_json::from_str(
            r#"[{"id":1,"title":"a","duration":10,"album":{"id":3,"title":"c"},
                 "dateAdded":"1970-01-01T00:00:01.000+0000"}]"#,
        )
        .unwrap();
        let value = serde_json::to_value(&playlist_entries(raw)[0]).unwrap();
        assert_eq!(value["id"], 1);
        assert_eq!(value["album"]["title"], "c");
        assert_eq!(value["addedAt"], 1000);
    }

    #[test]
    fn playlist_ownership() {
        let raw: RawPlaylist = serde_json::from_str(
            r#"{"uuid":"u","title":"t","description":"  ","squareImage":null,"type":"USER","creator":{"id":42}}"#,
        )
        .unwrap();
        let p = raw.into_summary(Some(42));
        assert!(p.mine);
        assert!(!p.editorial);
        assert_eq!(p.description, None);
    }

    #[test]
    fn cover_sizes_only_for_tidal_images() {
        let sizes = Some(CoverSizes {
            large_url: image_url("a-b-c", 1280),
            original_url: format!("{}/a/b/c/origin.jpg", images()),
        });
        for size in [160, 320, 640, 1280] {
            assert_eq!(cover_sizes(&image_url("a-b-c", size)), sizes);
        }
        for other in [
            "https://example.com/images/a/320x320.jpg",
            "https://resources.tidal.com/images.example.com/a/320x320.jpg",
            "https://resources.tidal.com/images/a/b/c/",
            "",
        ] {
            assert_eq!(cover_sizes(other), None, "{other}");
        }
    }

    #[test]
    fn resized_from_upgrades_tidal_covers() {
        assert_eq!(
            resized_from(&image_url("a-b-c", 160), 160, 640),
            Some(image_url("a-b-c", 640))
        );
        assert_eq!(
            resized_from(
                "https://resources.tidal.com/images/a/b/c/160x160.jpg",
                160,
                640
            )
            .as_deref(),
            Some("https://resources.tidal.com/images/a/b/c/640x640.jpg")
        );
        assert_eq!(
            resized_from("https://example.com/160x160.jpg", 160, 640),
            None
        );
        assert_eq!(
            resized_from(
                "https://resources.tidal.com/images/a/b/c/320x320.jpg",
                160,
                640
            ),
            None
        );
        assert_eq!(
            resized_from("https://resources.tidal.com/images/160x160.jpg", 160, 640),
            None
        );
        assert_eq!(
            resized_from(
                "https://resources.tidal.com/images.evil/a/160x160.jpg",
                160,
                640
            ),
            None
        );
    }
}
