//! What the guests' page receives (gitea#25): tracks, albums and state, nothing else leaves
//! the app.

use serde::{Deserialize, Serialize};

use super::api::{GuestSkip, MAX_QUEUE, Snapshot};
use super::guests::Guests;
use super::rules::JamRules;
use crate::player::blind::{Choice, Mode, Phase, PlayerResult, PlayerView};
use crate::tidal::models::{AlbumSummary, ArtistRef, Track};

fn artist_names(artists: &[ArtistRef]) -> String {
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Track as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "WireGuestTrack")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct GuestTrack {
    #[cfg_attr(test, ts(type = "number"))]
    pub id: u64,
    pub title: String,
    pub artists: String,
    pub album: String,
    pub cover: Option<String>,
    /// Large cover (640×640) for "Now playing" (derived from `cover` for older servers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_large: Option<String>,
    pub duration: u32,
    /// Guest who added it to the manual queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Jam batch that added it (gitea#223): its author's page offers to remove it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<u32>,
    /// Album ID when known (`None` for older servers, #176).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(type = "number | null"))]
    pub album_id: Option<u64>,
    /// Individual artist links when known (empty for older servers, #176).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artist_refs: Vec<ArtistRef>,
}

/// `GuestTrack` read back from a remote-control server: older servers only send `cover`
/// (160×160), so `cover_large` is derived from it when absent.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireGuestTrack {
    id: u64,
    title: String,
    artists: String,
    album: String,
    cover: Option<String>,
    #[serde(default)]
    cover_large: Option<String>,
    duration: u32,
    #[serde(default)]
    by: Option<String>,
    #[serde(default)]
    batch: Option<u32>,
    #[serde(default)]
    album_id: Option<u64>,
    #[serde(default)]
    artist_refs: Vec<ArtistRef>,
}

impl From<WireGuestTrack> for GuestTrack {
    fn from(w: WireGuestTrack) -> Self {
        let cover_large = w
            .cover_large
            .or_else(|| w.cover.as_deref().and_then(crate::tidal::large_cover_url));
        Self {
            id: w.id,
            title: w.title,
            artists: w.artists,
            album: w.album,
            cover: w.cover,
            cover_large,
            duration: w.duration,
            by: w.by,
            batch: w.batch,
            album_id: w.album_id,
            artist_refs: w.artist_refs,
        }
    }
}

impl From<&Track> for GuestTrack {
    fn from(t: &Track) -> Self {
        let title = match t.version.as_deref().filter(|v| !v.is_empty()) {
            Some(v) => format!("{} ({v})", t.title),
            None => t.title.clone(),
        };
        Self {
            id: t.id.0,
            title,
            artists: artist_names(&t.artists),
            album: t.album.title.clone(),
            cover: t.album.cover_small_url.clone(),
            cover_large: t.album.cover_large_url.clone(),
            duration: t.duration,
            by: None,
            batch: None,
            album_id: (t.album.id > 0).then_some(t.album.id),
            artist_refs: t.artists.clone(),
        }
    }
}

/// Album from a Jam search (gitea#223).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestAlbum {
    pub id: u64,
    pub title: String,
    pub artists: String,
    pub cover: Option<String>,
    pub tracks: Option<u32>,
    pub year: Option<String>,
}

impl From<&AlbumSummary> for GuestAlbum {
    fn from(a: &AlbumSummary) -> Self {
        Self {
            id: a.id,
            title: a.title.clone(),
            artists: artist_names(&a.artists),
            cover: a.cover_url.clone(),
            tracks: a.number_of_tracks,
            year: a
                .release_date
                .as_deref()
                .and_then(|d| d.get(..4))
                .map(str::to_owned),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestState {
    pub now: Option<GuestTrack>,
    pub paused: bool,
    /// Guests can pause and resume (gitea#222, the host's choice).
    pub controls: bool,
    /// Guests can add (the host can suspend additions, gitea#288).
    pub adds: bool,
    /// Guests can add a whole album (gitea#288).
    pub albums: bool,
    /// Pending tracks at most per guest, if the host set a limit (gitea#288).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Manual queue (with the guest's name) then the rest of the context, `MAX_QUEUE` at most.
    pub queue: Vec<GuestTrack>,
    /// Blind test open to guests (gitea#441).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blind: Option<GuestBlind>,
    /// Volume, only if the host lets guests set it (gitea#449).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<GuestVolume>,
    /// Instant (ms since the epoch, host's time) when the current track would have started,
    /// while playing (gitea#448, `clock.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    /// Position in ms, while paused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u64>,
    /// The current track has lyrics; absent until a guest has asked for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<bool>,
    /// Vote to skip the current track (gitea#433), only if the host allows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip: Option<GuestSkip>,
}

/// Volume as the guests see it (gitea#449).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestVolume {
    pub level: u8,
    /// The host's cap: the slider does not go higher.
    pub max: u8,
    /// Sound muted by the host: the slider is greyed out.
    pub muted: bool,
}

/// Blind test as the guests see it (gitea#441): never the answer before the reveal, nor the
/// players' entries.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestBlind {
    pub title: String,
    pub mode: Mode,
    pub phase: Phase,
    pub round: usize,
    /// Moves with each track to guess (`BlindTestView::dealt`), for the page to ask again.
    pub dealt: usize,
    pub rounds: usize,
    pub clip_start: f64,
    pub clip_length: f64,
    pub choices: Vec<Choice>,
    /// Ranking, with who answered the current round.
    pub players: Vec<PlayerView>,
    /// Planned automatic reveal (ms since the epoch).
    pub reveal_at: Option<i64>,
    /// Last revealed round: its track and everyone's result.
    pub last: Option<GuestRound>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestRound {
    pub round: usize,
    pub track: GuestTrack,
    pub players: Vec<PlayerResult>,
}

impl GuestBlind {
    fn new(view: &crate::player::blind::BlindTestView) -> Self {
        let last = (view.phase != Phase::Guess)
            .then(|| view.results.last())
            .flatten()
            .map(|r| GuestRound {
                round: view.results.len(),
                track: GuestTrack::from(&r.track),
                players: r.players.clone(),
            });
        Self {
            title: view.title.clone(),
            mode: view.mode,
            phase: view.phase,
            round: view.round,
            dealt: view.dealt,
            rounds: view.rounds,
            clip_start: view.clip_start,
            clip_length: view.clip_length,
            choices: view.choices.clone(),
            players: view.players.clone(),
            reveal_at: view.reveal_at,
            last,
        }
    }
}

impl GuestState {
    pub fn new(snapshot: &Snapshot, guests: &Guests, rules: &JamRules, adds: bool) -> Self {
        let manual = snapshot.manual.iter().map(|t| GuestTrack {
            by: guests.name(t.id.0).map(str::to_owned),
            batch: guests.batch(t.id.0),
            ..GuestTrack::from(t)
        });
        Self {
            now: snapshot.now.as_ref().map(GuestTrack::from),
            paused: snapshot.paused,
            controls: rules.guest_controls,
            adds: adds && snapshot.jam_game().is_none(),
            albums: rules.albums,
            limit: rules.max_pending,
            queue: manual
                .chain(snapshot.upcoming.iter().map(GuestTrack::from))
                .take(MAX_QUEUE)
                .collect(),
            blind: snapshot.jam_game().map(GuestBlind::new),
            volume: rules.guest_volume.then_some(GuestVolume {
                level: snapshot.volume.level,
                max: rules.guest_volume_max,
                muted: snapshot.volume.muted,
            }),
            started_at: None,
            position: None,
            lyrics: None,
            skip: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jam::testing::track;

    #[test]
    fn guest_track_forwards_cover_large_url() {
        let mut t = track(1);
        t.album.cover_large_url = Some("https://resources.tidal.com/images/a/b/640x640.jpg".into());
        let guest = GuestTrack::from(&t);
        assert_eq!(
            guest.cover_large.as_deref(),
            Some("https://resources.tidal.com/images/a/b/640x640.jpg")
        );
    }

    #[test]
    fn guest_track_derives_cover_large_for_older_servers() {
        let older = r#"{"id":1,"title":"T","artists":"A","album":"Al","cover":"https://resources.tidal.com/images/a/b/160x160.jpg","duration":200}"#;
        let guest: GuestTrack = serde_json::from_str(older).unwrap();
        assert_eq!(
            guest.cover_large.as_deref(),
            Some("https://resources.tidal.com/images/a/b/640x640.jpg")
        );

        let non_tidal = r#"{"id":1,"title":"T","artists":"A","album":"Al","cover":"https://example.com/160x160.jpg","duration":200}"#;
        let guest: GuestTrack = serde_json::from_str(non_tidal).unwrap();
        assert_eq!(guest.cover_large, None);

        let explicit = r#"{"id":1,"title":"T","artists":"A","album":"Al","cover":"https://resources.tidal.com/images/a/b/160x160.jpg","coverLarge":"https://example.com/custom.jpg","duration":200}"#;
        let guest: GuestTrack = serde_json::from_str(explicit).unwrap();
        assert_eq!(
            guest.cover_large.as_deref(),
            Some("https://example.com/custom.jpg")
        );
    }
}
