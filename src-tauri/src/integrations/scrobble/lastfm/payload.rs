//! Last.fm scrobble and now-playing payload formatting (#154), pure logic.
//!
//! Last.fm matches artists literally rather than splitting `"A, B"`, so only the primary artist
//! (`track.artists[0]`) is sent. Scrobbles older than 14 days are rejected by Last.fm and dropped
//! locally before sending.

use serde::{Deserialize, Serialize};

use crate::tidal::models::Track;

/// Last.fm rejects scrobbles older than 14 days.
pub const MAX_AGE_SECS: i64 = 14 * 24 * 60 * 60;
const MAX_FIELD_CHARS: usize = 500;

/// Stored scrobble entry kept in SQLite while waiting to be sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrobbleEntry {
    pub artist: String,
    pub track: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    pub timestamp: i64,
}

pub fn from_track(track: &Track, timestamp: i64) -> Option<ScrobbleEntry> {
    let (artist, title, album, duration) = metadata(track)?;
    Some(ScrobbleEntry {
        artist,
        track: title,
        album,
        duration,
        timestamp,
    })
}

pub fn is_expired(payload: &str, now_secs: i64) -> bool {
    let Ok(entry) = serde_json::from_str::<ScrobbleEntry>(payload) else {
        return true;
    };
    now_secs.saturating_sub(entry.timestamp) > MAX_AGE_SECS
}

pub fn now_playing_params(track: &Track) -> Option<Vec<(String, String)>> {
    let (artist, title, album, duration) = metadata(track)?;
    let mut params = vec![("artist".to_owned(), artist), ("track".to_owned(), title)];
    if let Some(album) = album {
        params.push(("album".to_owned(), album));
    }
    if let Some(duration) = duration {
        params.push(("duration".to_owned(), duration.to_string()));
    }
    Some(params)
}

pub fn scrobble_params(entries: &[ScrobbleEntry]) -> Vec<(String, String)> {
    let mut params = Vec::with_capacity(entries.len() * 5);
    for (i, entry) in entries.iter().enumerate() {
        params.push((format!("artist[{i}]"), entry.artist.clone()));
        params.push((format!("track[{i}]"), entry.track.clone()));
        params.push((format!("timestamp[{i}]"), entry.timestamp.to_string()));
        if let Some(album) = &entry.album {
            params.push((format!("album[{i}]"), album.clone()));
        }
        if let Some(duration) = entry.duration {
            params.push((format!("duration[{i}]"), duration.to_string()));
        }
    }
    params
}

fn metadata(track: &Track) -> Option<(String, String, Option<String>, Option<u32>)> {
    let artist = track
        .artists
        .first()
        .map(|a| a.name.trim())
        .filter(|s| !s.is_empty())?;
    let base_title = track.title.trim();
    if base_title.is_empty() {
        return None;
    }
    let title = match &track.version {
        Some(v) if !v.trim().is_empty() => format!("{base_title} ({})", v.trim()),
        _ => base_title.to_owned(),
    };
    let album = Some(track.album.title.trim())
        .filter(|a| !a.is_empty())
        .map(cut);
    let duration = (track.duration > 0).then_some(track.duration);
    Some((cut(artist), cut(&title), album, duration))
}

fn cut(s: &str) -> String {
    s.chars().take(MAX_FIELD_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidal::models::{AlbumRef, ArtistRef, TrackId};

    fn track() -> Track {
        Track {
            id: TrackId(42),
            title: "Time".into(),
            version: Some("Live".into()),
            duration: 276,
            artists: vec![
                ArtistRef {
                    id: 1,
                    name: "Primary".into(),
                },
                ArtistRef {
                    id: 2,
                    name: "Featured".into(),
                },
            ],
            album: AlbumRef {
                id: 3,
                title: "Inception".into(),
                cover_url: None,
                cover_small_url: None,
                cover_large_url: None,
                color: None,
            },
            explicit: false,
            ai: false,
            hires: true,
            isrc: None,
        }
    }

    #[test]
    fn uses_primary_artist_only_and_formats_title() {
        let entry = from_track(&track(), 1_700_000_000).unwrap();
        assert_eq!(entry.artist, "Primary");
        assert_eq!(entry.track, "Time (Live)");
        assert_eq!(entry.album.as_deref(), Some("Inception"));
        assert_eq!(entry.duration, Some(276));
        assert_eq!(entry.timestamp, 1_700_000_000);
    }

    #[test]
    fn omits_empty_album_and_zero_duration() {
        let mut t = track();
        t.version = None;
        t.album.title = "   ".into();
        t.duration = 0;
        let params = now_playing_params(&t).unwrap();
        assert_eq!(
            params,
            vec![
                ("artist".into(), "Primary".into()),
                ("track".into(), "Time".into()),
            ]
        );
    }

    #[test]
    fn expires_after_fourteen_days() {
        let entry = from_track(&track(), 1_000_000).unwrap();
        let json = serde_json::to_string(&entry).unwrap();
        assert!(!is_expired(&json, 1_000_000 + MAX_AGE_SECS));
        assert!(is_expired(&json, 1_000_000 + MAX_AGE_SECS + 1));
        assert!(is_expired("not-json", 1_000_000));
    }

    #[test]
    fn batch_params_are_indexed() {
        let a = from_track(&track(), 100).unwrap();
        let mut t2 = track();
        t2.version = None;
        t2.album.title.clear();
        t2.duration = 0;
        let b = from_track(&t2, 200).unwrap();
        let params = scrobble_params(&[a, b]);
        assert!(params.contains(&("artist[0]".into(), "Primary".into())));
        assert!(params.contains(&("track[0]".into(), "Time (Live)".into())));
        assert!(params.contains(&("album[0]".into(), "Inception".into())));
        assert!(params.contains(&("duration[0]".into(), "276".into())));
        assert!(params.contains(&("timestamp[0]".into(), "100".into())));
        assert!(params.contains(&("artist[1]".into(), "Primary".into())));
        assert!(params.contains(&("track[1]".into(), "Time".into())));
        assert!(params.contains(&("timestamp[1]".into(), "200".into())));
        assert!(
            !params
                .iter()
                .any(|(k, _)| k == "album[1]" || k == "duration[1]")
        );
    }
}
