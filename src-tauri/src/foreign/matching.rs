//! Picks the TIDAL tracks and albums that match a link from another service (gitea#229). Pure logic,
//! tested: a stable sort keeps TIDAL's order on equal scores.

use super::meta::{Wanted, first_artist, strip_decorations};
use crate::text::fold;
use crate::tidal::models::{AlbumSummary, ArtistRef, Track};

/// Results shown at most for a link.
pub const MAX_MATCHES: usize = 10;
/// Tolerated duration gap between two services, in seconds.
const DURATION_SLACK: u32 = 3;

/// Words alone: no punctuation, apostrophes removed ("don't" = "dont").
fn words(text: &str) -> String {
    text.replace(['\'', '\u{2019}'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Words whatever their case and accents (#293).
fn normalize(text: &str) -> String {
    words(&fold(text))
}

/// Same title, accents included: "Péché" before "Pêche" between two equal scores. A wanted title
/// without accents says nothing: its source may have dropped them, TIDAL's order is kept.
fn same_accents(found: &str, wanted: &str) -> bool {
    let written = |title: &str| words(&strip_decorations(title).to_lowercase());
    let title = written(wanted);
    title != fold(&title) && written(found) == title
}

fn title_score(found: &str, wanted: &str) -> u32 {
    let (found, wanted) = (
        normalize(&strip_decorations(found)),
        normalize(&strip_decorations(wanted)),
    );
    if found.is_empty() || wanted.is_empty() {
        0
    } else if found == wanted {
        4
    } else if found.contains(&wanted) || wanted.contains(&found) {
        2
    } else {
        0
    }
}

fn artist_score(found: &[ArtistRef], wanted: Option<&str>) -> u32 {
    let Some(wanted) = wanted
        .map(|a| normalize(first_artist(a)))
        .filter(|a| !a.is_empty())
    else {
        return 0;
    };
    let hit = found.iter().any(|a| {
        let name = normalize(&a.name);
        !name.is_empty() && (name == wanted || name.contains(&wanted) || wanted.contains(&name))
    });
    if hit { 2 } else { 0 }
}

/// Tracks of a search ranked by likeness to the wanted track; only those whose name is alike are
/// kept, if there are any.
pub fn rank_tracks(mut tracks: Vec<Track>, wanted: &Wanted) -> Vec<Track> {
    let score = |t: &Track| {
        let duration = wanted
            .duration
            .is_some_and(|d| t.duration.abs_diff(d) <= DURATION_SLACK);
        let album = wanted
            .album
            .as_deref()
            .is_some_and(|a| normalize(&t.album.title) == normalize(a));
        title_score(&t.title, &wanted.title)
            + artist_score(&t.artists, wanted.artist.as_deref())
            + u32::from(duration)
            + u32::from(album)
    };
    tracks.sort_by_key(|t| std::cmp::Reverse((score(t), same_accents(&t.title, &wanted.title))));
    if tracks
        .iter()
        .any(|t| title_score(&t.title, &wanted.title) > 0)
    {
        tracks.retain(|t| title_score(&t.title, &wanted.title) > 0);
    }
    tracks.truncate(MAX_MATCHES);
    tracks
}

/// What the best candidate of a search is worth for an import (gitea#328): `None` if its name is not
/// like the wanted track's (nothing found), `Some(true)` if title, artist and duration (when known)
/// agree, `Some(false)` if it is doubtful.
pub fn verdict(track: &Track, wanted: &Wanted) -> Option<bool> {
    let title = title_score(&track.title, &wanted.title);
    if title == 0 {
        return None;
    }
    let artist =
        wanted.artist.is_none() || artist_score(&track.artists, wanted.artist.as_deref()) > 0;
    let duration = wanted
        .duration
        .is_none_or(|d| track.duration.abs_diff(d) <= DURATION_SLACK);
    Some(title == 4 && artist && duration)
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
    let score = |a: &AlbumSummary| {
        title_score(&a.title, &wanted.title) + artist_score(&a.artists, wanted.artist.as_deref())
    };
    albums.sort_by_key(|a| std::cmp::Reverse((score(a), same_accents(&a.title, &wanted.title))));
    if albums
        .iter()
        .any(|a| title_score(&a.title, &wanted.title) > 0)
    {
        albums.retain(|a| title_score(&a.title, &wanted.title) > 0);
    }
    albums.truncate(MAX_MATCHES);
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
            track(2, "Péché (Live)", "X", "Y", 1),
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
