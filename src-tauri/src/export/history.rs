//! Listening history in the library export (#346): `listening-history.json`, which Seaglass reads
//! back, and a CSV for spreadsheets. Same content as a batch of the history sync (gitea#430),
//! whole, so the same checks and the same merge apply to a file read back.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use super::{File, csv, iso_ms, names};
use crate::store::PlayBatch;
use crate::tidal::models::Track;
use crate::utc::Utc;

/// Version of the `listening-history.json` format, to raise if older versions of the app would
/// misread it.
const FORMAT: u32 = 1;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Written<'a> {
    format: u32,
    app: String,
    exported_at: String,
    #[serde(flatten)]
    history: &'a PlayBatch,
}

/// The lists stay raw: a play this version cannot read (a source added since) is left out, not
/// the whole file.
#[derive(Deserialize)]
struct Read {
    format: u32,
    plays: Vec<Value>,
    #[serde(default)]
    tracks: Vec<Value>,
    #[serde(default)]
    albums: Vec<Value>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum HistoryFileError {
    #[error("not a listening history")]
    Unknown,
    #[error("format {0}, newer than this version")]
    Newer(u32),
}

/// The two files, for plays already in the wanted order.
pub fn files(history: &PlayBatch, now: Utc) -> Result<[File; 2], serde_json::Error> {
    let doc = Written {
        format: FORMAT,
        app: format!("Seaglass {}", env!("CARGO_PKG_VERSION")),
        exported_at: now.iso(),
        history,
    };
    Ok([
        File {
            name: "listening-history.json".into(),
            content: serde_json::to_string(&doc)?,
        },
        File {
            name: "listening-history.csv".into(),
            content: plays_csv(history),
        },
    ])
}

/// The history in `text`, and how many of its plays could not be read. Not checked yet
/// (`PlayBatch::checked`).
pub fn read(text: &str) -> Result<(PlayBatch, usize), HistoryFileError> {
    // A file saved again by an editor may start with a byte order mark.
    let text = text.trim_start_matches(super::BOM);
    let file: Read = serde_json::from_str(text).map_err(|e| {
        tracing::info!("listening history file not read: {e}");
        HistoryFileError::Unknown
    })?;
    match file.format {
        0 => return Err(HistoryFileError::Unknown),
        1..=FORMAT => {}
        newer => return Err(HistoryFileError::Newer(newer)),
    }
    let total = file.plays.len();
    let history = PlayBatch {
        plays: readable(file.plays),
        tracks: readable(file.tracks),
        albums: readable(file.albums),
    };
    let unreadable = total - history.plays.len();
    Ok((history, unreadable))
}

fn readable<T: DeserializeOwned>(values: Vec<Value>) -> Vec<T> {
    values
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect()
}

fn plays_csv(history: &PlayBatch) -> String {
    let header = [
        "played_at",
        "tidal_id",
        "isrc",
        "title",
        "version",
        "artists",
        "album",
        "duration_seconds",
        "quality",
    ];
    let tracks: HashMap<u64, &Track> = history.tracks.iter().map(|t| (t.id.0, t)).collect();
    csv(
        &header,
        history.plays.iter().map(|p| {
            // The oldest plays may have no record of their track.
            let track = tracks.get(&p.track_id);
            let text = |of: fn(&Track) -> Option<&str>| {
                track.and_then(|t| of(t)).unwrap_or_default().to_owned()
            };
            vec![
                iso_ms(p.played_at),
                p.track_id.to_string(),
                text(|t| t.isrc.as_deref()),
                text(|t| Some(&t.title)),
                text(|t| t.version.as_deref()),
                track.map_or_else(
                    || p.artist.clone().unwrap_or_default(),
                    |t| names(t.artists.iter().map(|a| a.name.as_str())),
                ),
                text(|t| Some(&t.album.title)),
                p.duration.map(|d| d.to_string()).unwrap_or_default(),
                p.format
                    .as_ref()
                    .map(|f| f.quality.clone())
                    .unwrap_or_default(),
            ]
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::pins::is_uuid;
    use crate::store::{Play, PlayFormat, Store};
    use crate::tidal::models::{AlbumRef, AlbumSummary, ArtistRef, TrackId};

    const NOW: i64 = 1_793_276_645_123;

    fn track(id: u64) -> Track {
        Track {
            id: TrackId(id),
            title: format!("Été {id}"),
            version: None,
            duration: 215,
            artists: vec![
                ArtistRef {
                    id: 5,
                    name: "A".into(),
                },
                ArtistRef {
                    id: 6,
                    name: "B, C".into(),
                },
            ],
            album: AlbumRef {
                id: 9,
                title: "Album".into(),
                cover_url: Some("https://resources.tidal.com/images/a/320x320.jpg".into()),
                cover_small_url: None,
                cover_large_url: None,
                color: None,
            },
            explicit: false,
            ai: false,
            hires: true,
            isrc: Some("USAB12345678".into()),
        }
    }

    fn album() -> AlbumSummary {
        AlbumSummary {
            id: 9,
            title: "Album".into(),
            artists: vec![],
            cover_url: None,
            cover_large_url: None,
            color: None,
            release_date: None,
            number_of_tracks: None,
            album_type: None,
            explicit: false,
            ai: false,
            hires: true,
        }
    }

    fn play(store: &Store, id: u64, played_at: i64) {
        store
            .add_play(&Play {
                track: &track(id),
                album: &album(),
                source: None,
                played_at,
                format: Some(&PlayFormat {
                    quality: "LOSSLESS".into(),
                    codec: "flac".into(),
                    bit_depth: Some(16),
                    sample_rate: Some(44_100),
                    bit_perfect: true,
                }),
            })
            .unwrap();
    }

    fn written(store: &Store) -> [File; 2] {
        files(&store.every_play().unwrap(), Utc::from_secs(0)).unwrap()
    }

    /// What the import command does with a file.
    fn import(store: &Store, text: &str) -> usize {
        let (history, unreadable) = read(text).unwrap();
        assert_eq!(unreadable, 0);
        let restored = store.restore_plays(history.checked(NOW, is_uuid)).unwrap();
        restored.added
    }

    #[test]
    fn a_history_comes_back_whole_after_a_loss() {
        let store = Store::in_memory().unwrap();
        play(&store, 2, NOW);
        play(&store, 1, NOW - 60_000);
        let before = store.every_play().unwrap();
        let [json, _] = written(&store);

        store.clear_plays().unwrap();
        assert_eq!(import(&store, &json.content), 2);
        // Records, format, source device: nothing is lost.
        assert_eq!(store.every_play().unwrap(), before);
    }

    #[test]
    fn importing_twice_adds_nothing() {
        let store = Store::in_memory().unwrap();
        play(&store, 1, NOW - 60_000);
        let [json, _] = written(&store);
        play(&store, 1, NOW);
        assert_eq!(import(&store, &json.content), 0);
        assert_eq!(store.every_play().unwrap().plays.len(), 2);

        let other = Store::in_memory().unwrap();
        assert_eq!(import(&other, &json.content), 1);
        assert_eq!(import(&other, &json.content), 0);
    }

    #[test]
    fn a_play_of_a_later_version_is_left_out_alone() {
        let store = Store::in_memory().unwrap();
        play(&store, 1, NOW - 60_000);
        play(&store, 2, NOW);
        let [json, _] = written(&store);
        let mut doc: Value = serde_json::from_str(&json.content).unwrap();
        doc["plays"][0]["source"] = serde_json::json!({ "kind": "hologram" });
        let (history, unreadable) = read(&doc.to_string()).unwrap();
        assert_eq!((history.plays.len(), unreadable), (1, 1));
    }

    #[test]
    fn another_file_is_refused() {
        assert_eq!(read("").unwrap_err(), HistoryFileError::Unknown);
        assert_eq!(
            read("played_at,tidal_id").unwrap_err(),
            HistoryFileError::Unknown
        );
        // The library export next to it.
        let library = r#"{ "format": 1, "app": "Seaglass", "likedTracks": { "items": [] } }"#;
        assert_eq!(read(library).unwrap_err(), HistoryFileError::Unknown);
        assert_eq!(
            read(r#"{ "format": 0, "plays": [] }"#).unwrap_err(),
            HistoryFileError::Unknown
        );
        assert_eq!(
            read(r#"{ "format": 2, "plays": [] }"#).unwrap_err(),
            HistoryFileError::Newer(2)
        );
    }

    #[test]
    fn a_file_saved_again_with_a_mark_is_read() {
        let text = "\u{feff}{ \"format\": 1, \"plays\": [] }";
        assert_eq!(read(text).unwrap(), (PlayBatch::default(), 0));
    }

    #[test]
    fn the_csv_has_a_line_per_play_oldest_first() {
        let store = Store::in_memory().unwrap();
        play(&store, 2, NOW);
        play(&store, 1, NOW - 60_000);
        let [_, csv] = written(&store);
        let lines: Vec<&str> = csv.content.trim_end().split("\r\n").collect();
        assert_eq!(
            lines,
            [
                "\u{feff}played_at,tidal_id,isrc,title,version,artists,album,duration_seconds,quality",
                "2026-10-29T12:23:05Z,1,USAB12345678,Été 1,,\"A; B, C\",Album,215,LOSSLESS",
                "2026-10-29T12:24:05Z,2,USAB12345678,Été 2,,\"A; B, C\",Album,215,LOSSLESS",
            ]
        );
    }
}
