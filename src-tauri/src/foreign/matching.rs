//! Picks the TIDAL tracks and albums that match a link from another service (gitea#229). Pure logic,
//! tested: a stable sort keeps TIDAL's order on equal scores.

use std::collections::BTreeSet;

use super::meta::{Wanted, first_artist, strip_decorations};
use super::version::kinds;
use crate::text::{fold, lower, words};
use crate::tidal::models::{AlbumSummary, ArtistRef, Track};

/// Results shown at most for a link.
pub const MAX_MATCHES: usize = 10;
/// Tolerated duration gap between two services, in seconds.
const DURATION_SLACK: u32 = 3;

/// Words whatever their case and accents (#293).
fn normalize(text: &str) -> String {
    words(&fold(text))
}

/// The wanted track or album, prepared once for all the candidates.
struct Target {
    title: String,
    /// Title with its accents, if it has any: "Péché" before "Pêche" between two equal scores. A
    /// wanted title without accents says nothing: its source may have dropped them, TIDAL's order
    /// is kept.
    accented: Option<String>,
    /// Live, instrumental, remix… (#403).
    version: BTreeSet<&'static str>,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<u32>,
}

impl Target {
    fn new(wanted: &Wanted) -> Self {
        let bare = strip_decorations(&wanted.title);
        let (title, written) = (normalize(&bare), words(&lower(&bare)));
        Self {
            accented: (written != title).then_some(written),
            title,
            version: kinds(&wanted.title, None),
            artist: wanted.artist.as_deref().and_then(|a| {
                let artist = normalize(first_artist(a));
                (!artist.is_empty()).then_some(artist)
            }),
            album: wanted.album.as_deref().map(normalize),
            duration: wanted.duration,
        }
    }

    fn title_score(&self, found: &str) -> u32 {
        let (found, wanted) = (normalize(&strip_decorations(found)), &self.title);
        if found.is_empty() || wanted.is_empty() {
            0
        } else if found == *wanted {
            4
        } else if found.contains(wanted) || wanted.contains(&found) {
            2
        } else {
            0
        }
    }

    fn same_accents(&self, found: &str) -> bool {
        self.accented
            .as_ref()
            .is_some_and(|wanted| words(&lower(&strip_decorations(found))) == *wanted)
    }

    fn same_version(&self, found: &Track) -> bool {
        kinds(&found.title, found.version.as_deref()) == self.version
    }

    fn artist_score(&self, found: &[ArtistRef]) -> u32 {
        let Some(wanted) = &self.artist else {
            return 0;
        };
        let hit = found.iter().any(|a| {
            let name = normalize(&a.name);
            !name.is_empty() && (name.contains(wanted) || wanted.contains(&name))
        });
        if hit { 2 } else { 0 }
    }

    fn same_duration(&self, found: u32) -> Option<bool> {
        self.duration.map(|d| found.abs_diff(d) <= DURATION_SLACK)
    }
}

/// Tracks of a search ranked by likeness to the wanted track: title and artist, then the same version
/// (#403), then length and album. Only those whose name is alike are kept, if there are any.
pub fn rank_tracks(mut tracks: Vec<Track>, wanted: &Wanted) -> Vec<Track> {
    let target = Target::new(wanted);
    tracks.sort_by_cached_key(|t| {
        let album = target
            .album
            .as_ref()
            .is_some_and(|a| normalize(&t.album.title) == *a);
        let name = target.title_score(&t.title) + target.artist_score(&t.artists);
        let edition = u32::from(target.same_duration(t.duration) == Some(true)) + u32::from(album);
        std::cmp::Reverse((
            name,
            target.same_version(t),
            edition,
            target.same_accents(&t.title),
        ))
    });
    keep_alike(&mut tracks, |t| target.title_score(&t.title) > 0);
    tracks
}

/// Only those whose name is alike, if there are any, `MAX_MATCHES` at most.
fn keep_alike<T>(found: &mut Vec<T>, alike: impl Fn(&T) -> bool) {
    if found.iter().any(&alike) {
        found.retain(alike);
    }
    found.truncate(MAX_MATCHES);
}

/// What the best candidate of a search is worth for an import (gitea#328): `None` if its name is not
/// like the wanted track's (nothing found), `Some(true)` if title, version, artist and duration (when
/// known) agree, `Some(false)` if it is doubtful.
pub fn verdict(track: &Track, wanted: &Wanted) -> Option<bool> {
    let target = Target::new(wanted);
    let title = target.title_score(&track.title);
    if title == 0 {
        return None;
    }
    let artist = wanted.artist.is_none() || target.artist_score(&track.artists) > 0;
    let duration = target.same_duration(track.duration).unwrap_or(true);
    Some(title == 4 && target.same_version(track) && artist && duration)
}

/// Editions of the same ISRC: the one from the link's album first, compilations last.
pub fn rank_editions(mut tracks: Vec<Track>, album: Option<&str>) -> Vec<Track> {
    let album = album.map(normalize);
    tracks.sort_by_key(|t| {
        let same = album
            .as_deref()
            .is_some_and(|a| normalize(&t.album.title) == a);
        u8::from(!same)
    });
    tracks.truncate(MAX_MATCHES);
    tracks
}

pub fn rank_albums(mut albums: Vec<AlbumSummary>, wanted: &Wanted) -> Vec<AlbumSummary> {
    let target = Target::new(wanted);
    albums.sort_by_cached_key(|a| {
        let score = target.title_score(&a.title) + target.artist_score(&a.artists);
        std::cmp::Reverse((score, target.same_accents(&a.title)))
    });
    keep_alike(&mut albums, |a| target.title_score(&a.title) > 0);
    albums
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tidal::models::{AlbumRef, TrackId};

    fn track(id: u64, title: &str, artist: &str, album: &str, duration: u32) -> Track {
        Track {
            id: TrackId(id),
            title: title.into(),
            version: None,
            duration,
            artists: vec![ArtistRef {
                id,
                name: artist.into(),
            }],
            album: AlbumRef {
                id,
                title: album.into(),
                cover_url: None,
                cover_small_url: None,
                cover_large_url: None,
                color: None,
            },
            explicit: false,
            ai: false,
            hires: false,
            isrc: None,
        }
    }

    fn ids(tracks: &[Track]) -> Vec<u64> {
        tracks.iter().map(|t| t.id.0).collect()
    }

    #[test]
    fn the_matching_title_and_artist_come_first() {
        let wanted = Wanted {
            title: "Get Lucky (feat. Pharrell Williams and Nile Rodgers)".into(),
            artist: Some("Daft Punk, Pharrell Williams, Nile Rodgers".into()),
            album: Some("Random Access Memories".into()),
            duration: Some(370),
        };
        let found = vec![
            track(
                1,
                "Instant Crush",
                "Daft Punk",
                "Random Access Memories",
                337,
            ),
            track(2, "Get Lucky", "Halestorm", "Reanimate 2.0", 247),
            track(3, "Get Lucky (Radio Edit)", "Daft Punk", "Get Lucky", 248),
            track(
                4,
                "Get Lucky (feat. Pharrell Williams & Nile Rodgers)",
                "Daft Punk",
                "Random Access Memories",
                369,
            ),
        ];
        // The unrelated track disappears; the version from the link's album moves ahead.
        assert_eq!(ids(&rank_tracks(found, &wanted)), vec![4, 3, 2]);
    }

    #[test]
    fn editions_of_the_link_album_come_first() {
        let found = vec![
            track(
                1,
                "Get Lucky",
                "Daft Punk",
                "Decade of Summer: The 10s",
                369,
            ),
            track(2, "Get Lucky", "Daft Punk", "Random Access Memories", 369),
        ];
        assert_eq!(
            ids(&rank_editions(found, Some("Random Access Memories"))),
            vec![2, 1]
        );
    }

    #[test]
    fn import_verdicts() {
        let wanted = Wanted {
            title: "Dreams - 2004 Remaster".into(),
            artist: Some("Fleetwood Mac".into()),
            album: None,
            duration: Some(258),
        };
        let same = track(1, "Dreams (2004 Remaster)", "Fleetwood Mac", "Rumours", 257);
        assert_eq!(verdict(&same, &wanted), Some(true));
        let longer = track(2, "Dreams (Live)", "Fleetwood Mac", "Live", 290);
        assert_eq!(verdict(&longer, &wanted), Some(false));
        let other = track(3, "Dreams", "The Cranberries", "Everybody Else", 258);
        assert_eq!(verdict(&other, &wanted), Some(false));
        let unrelated = track(4, "Go Your Own Way", "Fleetwood Mac", "Rumours", 258);
        assert_eq!(verdict(&unrelated, &wanted), None);
    }

    fn song(title: &str) -> Wanted {
        Wanted {
            title: title.into(),
            artist: Some("X".into()),
            ..Wanted::default()
        }
    }

    /// Same artist, no known length: only the version tells them apart (#403).
    #[test]
    fn another_version_is_doubtful() {
        let plain = track(1, "Song", "X", "Y", 200);
        for title in [
            "Song - Instrumental",
            "Song (Instrumental)",
            "Song - Live",
            "Song (Live)",
            "Song (DJ X Remix)",
        ] {
            let version = track(2, title, "X", "Y", 200);
            assert_eq!(verdict(&plain, &song(title)), Some(false), "{title}");
            assert_eq!(verdict(&version, &song("Song")), Some(false), "{title}");
            assert_eq!(verdict(&version, &song(title)), Some(true), "{title}");
        }
        let mut field = track(3, "Song", "X", "Y", 200);
        field.version = Some("Live".into());
        assert_eq!(verdict(&field, &song("Song (Live)")), Some(true));
        assert_eq!(verdict(&field, &song("Song")), Some(false));
        // Spotify's suffix, TIDAL's field.
        for name in [
            "Unplugged",
            "Acapella",
            "Slowed",
            "Sped Up",
            "Karaoke",
            "Démo",
        ] {
            field.version = Some(name.into());
            let wanted = song(&format!("Song - {name}"));
            assert_eq!(verdict(&field, &wanted), Some(true), "{name}");
            assert_eq!(verdict(&plain, &wanted), Some(false), "{name}");
        }
        field.version = Some("Remastered 2011".into());
        assert_eq!(verdict(&field, &song("Song")), Some(true));
    }

    #[test]
    fn the_same_version_comes_before_the_same_length() {
        let found = || {
            vec![
                track(1, "Song", "X", "Y", 200),
                track(2, "Song (Live)", "X", "Z", 260),
                track(3, "Song (Live)", "Somebody", "Y", 200),
            ]
        };
        let wanted = |title: &str| Wanted {
            album: Some("Y".into()),
            duration: Some(200),
            ..song(title)
        };
        assert_eq!(
            ids(&rank_tracks(found(), &wanted("Song - Live"))),
            [2, 1, 3]
        );
        assert_eq!(ids(&rank_tracks(found(), &wanted("Song"))), [1, 2, 3]);
    }

    #[test]
    fn accents_do_not_matter() {
        let wanted = |title: &str, artist: &str| Wanted {
            title: title.into(),
            artist: Some(artist.into()),
            album: None,
            duration: Some(240),
        };
        let accented = track(1, "Déjà Vu", "Beyoncé", "B'Day", 240);
        let plain = track(2, "Deja Vu", "Beyonce", "B'Day", 240);
        assert_eq!(
            verdict(&accented, &wanted("Deja Vu", "Beyonce")),
            Some(true)
        );
        assert_eq!(verdict(&plain, &wanted("Déjà Vu", "Beyoncé")), Some(true));
        // Another letter in Japanese, not an accent.
        let glass = track(3, "ガラス", "X", "Y", 240);
        assert_eq!(verdict(&glass, &wanted("カラス", "X")), None);
    }

    #[test]
    fn the_same_accents_come_first() {
        let wanted = Wanted {
            title: "Péché".into(),
            ..Wanted::default()
        };
        let found = vec![
            track(1, "Pêche", "X", "Y", 1),
            track(2, "Péché (Remastered)", "X", "Y", 1),
        ];
        assert_eq!(ids(&rank_tracks(found, &wanted)), vec![2, 1]);
        // Accents dropped by the source: TIDAL's order, not the version written without them.
        let wanted = Wanted {
            title: "Hoppipolla".into(),
            ..Wanted::default()
        };
        let found = vec![
            track(1, "Hoppípolla", "X", "Y", 1),
            track(2, "Hoppipolla (The Tape Variations)", "X", "Y", 1),
        ];
        assert_eq!(ids(&rank_tracks(found, &wanted)), vec![1, 2]);
        // Accents written as separate characters, and one that only appears in lowercase.
        for (wanted, other, same) in [
            ("Pe\u{301}che\u{301}", "Pêche", "Péché"),
            ("İstanbul", "Istanbul", "İSTANBUL"),
        ] {
            let wanted = Wanted {
                title: wanted.into(),
                ..Wanted::default()
            };
            let found = vec![track(1, other, "X", "Y", 1), track(2, same, "X", "Y", 1)];
            assert_eq!(ids(&rank_tracks(found, &wanted)), vec![2, 1], "{same}");
        }
    }

    #[test]
    fn nothing_alike_keeps_tidal_order() {
        let wanted = Wanted {
            title: "Inconnu".into(),
            ..Wanted::default()
        };
        let found = vec![track(1, "A", "X", "Y", 1), track(2, "B", "X", "Y", 1)];
        assert_eq!(ids(&rank_tracks(found, &wanted)), vec![1, 2]);
    }
}
