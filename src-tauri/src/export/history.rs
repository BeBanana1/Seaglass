//! Listening history in the library export (#346): `listening-history.json`, which Seaglass reads
//! back, and a CSV for spreadsheets. Same content as a batch of the history sync (gitea#430),
//! whole, so the same checks and the same merge apply to a file read back.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::de::{DeserializeOwned, Deserializer as _, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use thiserror::Error;

use super::{File, csv, iso_ms, names};
use crate::store::{MAX_PLAYS, PlayBatch, SyncPlay};
use crate::tidal::models::{AlbumSummary, Track};
use crate::utc::Utc;

/// Version of the `listening-history.json` format, to raise if older versions of the app would
/// misread it.
const FORMAT: u32 = 1;
/// Largest file read (#350), like the page before it sends one. A full history is 23 MB
/// (`docs/player.md`).
const MAX_FILE: usize = 200 * 1024 * 1024;
/// Most plays kept.
const KEPT: usize = MAX_PLAYS as usize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Written<'a> {
    format: u32,
    app: String,
    exported_at: String,
    #[serde(flatten)]
    history: &'a PlayBatch,
}

/// The lists stay text, read one item at a time (`each`): a play this version cannot read (a source
/// added since) is left out, not the whole file, and nothing is held but what is kept.
#[derive(Deserialize)]
struct Read<'a> {
    format: u32,
    #[serde(borrow)]
    plays: &'a RawValue,
    #[serde(borrow, default)]
    tracks: Option<&'a RawValue>,
    #[serde(borrow, default)]
    albums: Option<&'a RawValue>,
}

/// What a file holds.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    /// The most recent plays, as many as the history keeps, oldest first, checked
    /// (`SyncPlay::checked`), with their records.
    pub history: PlayBatch,
    /// Several times in the file.
    pub duplicates: usize,
    /// Older than all those of `history`, which is full.
    pub too_old: usize,
    /// Unreadable, or with an impossible date or duration.
    pub invalid: usize,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum HistoryFileError {
    #[error("not a listening history")]
    Unknown,
    #[error("format {0}, newer than this version")]
    Newer(u32),
    #[error("too large")]
    TooLarge,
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

/// The history in `text`. `now_ms` and `is_uuid`: for the checks (`SyncPlay::checked`).
pub fn read(
    text: &str,
    now_ms: i64,
    is_uuid: impl Fn(&str) -> bool,
) -> Result<Found, HistoryFileError> {
    if text.len() > MAX_FILE {
        return Err(HistoryFileError::TooLarge);
    }
    let unknown = |e: serde_json::Error| {
        tracing::info!("listening history file not read: {e}");
        HistoryFileError::Unknown
    };
    // A file saved again by an editor may start with a byte order mark.
    let text = text.trim_start_matches(super::BOM);
    let file: Read = serde_json::from_str(text).map_err(unknown)?;
    match file.format {
        0 => return Err(HistoryFileError::Unknown),
        1..=FORMAT => {}
        newer => return Err(HistoryFileError::Newer(newer)),
    }
    let mut found = Newest::default();
    let mut invalid = 0;
    each(file.plays, |play: Option<SyncPlay>| {
        match play.and_then(|p| p.checked(now_ms, &is_uuid)) {
            Some(play) => found.add(play),
            None => invalid += 1,
        }
    })
    .map_err(unknown)?;
    found.cut();
    let mut plays = found.plays;
    plays.reverse();

    let track_ids = plays.iter().map(|p| p.track_id).collect();
    let album_ids = plays.iter().filter_map(|p| p.album_id).collect();
    let tracks = records(file.tracks, track_ids, |t: &Track| t.id.0).map_err(unknown)?;
    let albums = records(file.albums, album_ids, |a: &AlbumSummary| a.id).map_err(unknown)?;
    let history = PlayBatch {
        plays,
        tracks,
        albums,
    };
    Ok(Found {
        history: history.with_checked_records(),
        duplicates: found.duplicates,
        too_old: found.too_old,
        invalid,
    })
}

/// The `KEPT` most recent of the plays added, once each.
#[derive(Default)]
struct Newest {
    plays: Vec<SyncPlay>,
    duplicates: usize,
    too_old: usize,
}

impl Newest {
    fn add(&mut self, play: SyncPlay) {
        self.plays.push(play);
        if self.plays.len() >= 2 * KEPT {
            self.cut();
        }
    }

    /// Most recent first. A play is its track and its date, like in the store.
    fn cut(&mut self) {
        let all = self.plays.len();
        self.plays
            .sort_by_key(|p| (Reverse(p.played_at), p.track_id));
        self.plays.dedup_by_key(|p| (p.played_at, p.track_id));
        let distinct = self.plays.len();
        self.plays.truncate(KEPT);
        self.duplicates += all - distinct;
        self.too_old += distinct - self.plays.len();
    }
}

/// The records of `wanted` in a list, the first one of each.
fn records<T: DeserializeOwned>(
    list: Option<&RawValue>,
    mut wanted: HashSet<u64>,
    id: impl Fn(&T) -> u64,
) -> serde_json::Result<Vec<T>> {
    let mut found = Vec::new();
    if let Some(list) = list {
        each(list, |record: Option<T>| {
            if let Some(record) = record.filter(|r| wanted.remove(&id(r))) {
                found.push(record);
            }
        })?;
    }
    Ok(found)
}

/// Gives each item of a list to `take`, `None` if it is not a readable `T`. Fails if `list` is not
/// a list.
fn each<T: DeserializeOwned>(
    list: &RawValue,
    take: impl FnMut(Option<T>),
) -> serde_json::Result<()> {
    struct Items<F>(F);

    impl<'de, F: FnMut(&'de RawValue)> Visitor<'de> for Items<F> {
        type Value = ();

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list")
        }

        fn visit_seq<A: SeqAccess<'de>>(mut self, mut items: A) -> Result<(), A::Error> {
            while let Some(item) = items.next_element()? {
                (self.0)(item);
            }
            Ok(())
        }
    }

    let mut take = take;
    let items = Items(|item: &RawValue| take(serde_json::from_str(item.get()).ok()));
    serde_json::Deserializer::from_str(list.get()).deserialize_seq(items)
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
    use crate::tidal::models::{AlbumRef, ArtistRef, TrackId};
    use serde_json::Value;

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
            duration: None,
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
        let found = read(text, NOW, is_uuid).unwrap();
        assert_eq!(found.invalid, 0);
        store.restore_plays(found.history).unwrap().added
    }

    fn refused(text: &str) -> HistoryFileError {
        read(text, NOW, is_uuid).unwrap_err()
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
        let found = read(&doc.to_string(), NOW, is_uuid).unwrap();
        assert_eq!((found.history.plays.len(), found.invalid), (1, 1));
        // Nor a record without its play.
        assert_eq!(found.history.tracks.len(), 1);
    }

    /// #350: whatever the file holds, no more than a full history is kept, the most recent plays.
    #[test]
    fn only_the_most_recent_plays_of_a_file_are_kept() {
        let device = "00000000-0000-4000-8000-000000000000";
        let line = |track: usize, at: usize| {
            format!(r#"{{"device":"{device}","trackId":{track},"playedAt":{at}}}"#)
        };
        // Oldest first, more than one cut, then one again and an impossible date.
        let count = 2 * KEPT + 10;
        let mut plays: Vec<String> = (0..count).map(|at| line(1, at)).collect();
        plays.push(line(1, count - 1));
        plays.push(line(2, usize::MAX / 4));
        let text = format!(r#"{{ "plays": [{}], "format": 1 }}"#, plays.join(","));
        let found = read(&text, NOW, is_uuid).unwrap();
        let kept: Vec<i64> = found.history.plays.iter().map(|p| p.played_at).collect();
        assert_eq!(kept.len(), KEPT);
        assert_eq!(kept.first(), Some(&((count - KEPT) as i64)));
        assert_eq!(kept.last(), Some(&(count as i64 - 1)));
        assert_eq!(
            (found.duplicates, found.too_old, found.invalid),
            (1, count - KEPT, 1)
        );
    }

    #[test]
    fn another_file_is_refused() {
        assert_eq!(refused(""), HistoryFileError::Unknown);
        assert_eq!(refused("played_at,tidal_id"), HistoryFileError::Unknown);
        assert_eq!(
            refused(r#"{ "format": 1, "plays": {} }"#),
            HistoryFileError::Unknown
        );
        // The library export next to it.
        let library = r#"{ "format": 1, "app": "Seaglass", "likedTracks": { "items": [] } }"#;
        assert_eq!(refused(library), HistoryFileError::Unknown);
        assert_eq!(
            refused(r#"{ "format": 0, "plays": [] }"#),
            HistoryFileError::Unknown
        );
        assert_eq!(
            refused(r#"{ "format": 2, "plays": [] }"#),
            HistoryFileError::Newer(2)
        );
    }

    #[test]
    fn a_file_saved_again_with_a_mark_is_read() {
        let text = "\u{feff}{ \"format\": 1, \"plays\": [] }";
        assert_eq!(read(text, NOW, is_uuid).unwrap(), Found::default());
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
