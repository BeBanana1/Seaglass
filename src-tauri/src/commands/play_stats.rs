//! Local listening statistics (gitea#326): most played tracks, albums and artists over a
//! period, listening time. Computed in SQL over this device's history
//! (`store::stats`); only the tracks of old plays (before 0.5.33, recorded
//! without their metadata) and the artists' pictures are requested from TIDAL, once, then
//! stored. The v1 API has no grouped read of tracks (`tracks?ids=` answers 400
//! "ISRC is missing", checked on 2026-11-12): the ranking's tracks are completed right
//! away, the others in the background, once per session, for the listening time.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::State;

use super::play_history::now_ms;
use super::{AppState, CmdResult, err};
use crate::store::{CountedTrack, Span, Store, TopArtist};
use crate::tidal::models::{AlbumSummary, ArtistSummary, Track, TrackId};
use crate::tidal::{ArtistsRead, TidalClient};

const TRACK_LIMIT: usize = 50;
const CARD_LIMIT: usize = 24;
/// Tracks completed in parallel.
const FETCH_PARALLEL: usize = 6;
/// Old tracks completed in the background at most, per session.
const BACKFILL_LIMIT: usize = 2_000;
/// Of these, how many are asked for before saving them.
const BACKFILL_BATCH: usize = 60;
static BACKFILL: Mutex<Backfill> = Mutex::new(Backfill::Idle);
const DAY_MS: i64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum StatsPeriod {
    Week,
    Month,
    Year,
    All,
}

impl StatsPeriod {
    /// Start of the period (ms): sliding windows, 0 for the whole history.
    fn since(self, now: i64) -> i64 {
        match self {
            Self::Week => now - 7 * DAY_MS,
            Self::Month => now - 30 * DAY_MS,
            Self::Year => now - 365 * DAY_MS,
            Self::All => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct Counted<T> {
    pub item: T,
    #[cfg_attr(test, ts(type = "number"))]
    pub plays: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct PlayStats {
    #[cfg_attr(test, ts(type = "number"))]
    pub plays: i64,
    /// Approximate listening time: sum of the durations of the tracks played, in seconds.
    #[cfg_attr(test, ts(type = "number"))]
    pub seconds: i64,
    /// Plays whose duration is unknown, missing from `seconds`.
    #[cfg_attr(test, ts(type = "number"))]
    pub unknown: i64,
    pub tracks: Vec<Counted<Track>>,
    pub albums: Vec<Counted<AlbumSummary>>,
    pub artists: Vec<Counted<ArtistSummary>>,
}

#[tauri::command]
pub async fn play_stats(state: State<'_, AppState>, period: StatsPeriod) -> CmdResult<PlayStats> {
    let Some(store) = state.store.clone() else {
        return Ok(PlayStats::default());
    };
    let span = Span::since(period.since(now_ms()));
    let top = blocking(&store, move |s| s.top_tracks(span, 1, TRACK_LIMIT)).await?;
    let tracks = complete(&state.tidal, &store, top).await;
    let mut stats = blocking(&store, move |s| {
        let totals = s.play_totals(span)?;
        let albums = s.top_albums(span, 1, CARD_LIMIT)?;
        Ok(PlayStats {
            plays: totals.plays,
            seconds: totals.seconds,
            unknown: totals.unknown,
            tracks,
            albums: albums
                .into_iter()
                .map(|(item, plays)| Counted { item, plays })
                .collect(),
            artists: Vec::new(),
        })
    })
    .await?;
    stats.artists = artists(&state.tidal, &store, span, CARD_LIMIT).await?;
    if stats.unknown > 0 {
        start_backfill(&state.tidal, &store);
    }
    Ok(stats)
}

/// Where the completion of the history is: one at a time (#534).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backfill {
    /// To be done, or done again: TIDAL did not answer (#456), or the history changed.
    Idle,
    /// `again`: the history changed meanwhile, the run starts over.
    Running {
        again: bool,
    },
    Done,
}

impl Backfill {
    /// Whether to start a run.
    fn start(&mut self) -> bool {
        let idle = *self == Self::Idle;
        if idle {
            *self = Self::Running { again: false };
        }
        idle
    }

    fn history_changed(&mut self) {
        *self = match self {
            Self::Running { .. } => Self::Running { again: true },
            Self::Idle | Self::Done => Self::Idle,
        };
    }

    /// A run ended, `finished` if TIDAL answered for everything. Whether it starts over.
    fn ended(&mut self, finished: bool) -> bool {
        let again = *self == Self::Running { again: true };
        *self = match (again, finished) {
            (true, _) => Self::Running { again: false },
            (false, true) => Self::Done,
            (false, false) => Self::Idle,
        };
        again
    }
}

fn backfill_state<T>(change: impl FnOnce(&mut Backfill) -> T) -> T {
    change(&mut BACKFILL.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Starts `backfill` once per session, or again if TIDAL did not answer (#456).
pub(super) fn start_backfill(tidal: &Arc<TidalClient>, store: &Arc<Store>) {
    if !backfill_state(Backfill::start) {
        return;
    }
    let (tidal, store) = (tidal.clone(), store.clone());
    tauri::async_runtime::spawn(async move {
        loop {
            let finished = backfill(&tidal, &store).await;
            if !backfill_state(|b| b.ended(finished)) {
                break;
            }
        }
    });
}

/// The history has other plays now, imported or of another account: some may be incomplete (#534).
pub(super) fn allow_backfill() {
    backfill_state(Backfill::history_changed);
}

/// Ranking of tracks: those of old plays recorded without metadata are
/// requested from TIDAL and stored; a track not found (removed from the catalog) drops out.
pub(super) async fn complete(
    tidal: &Arc<TidalClient>,
    store: &Arc<Store>,
    top: Vec<CountedTrack>,
) -> Vec<Counted<Track>> {
    let missing: Vec<TrackId> = top
        .iter()
        .filter(|(_, track, _)| track.is_none())
        .map(|(id, _, _)| *id)
        .collect();
    let fetched = fetch(tidal, &missing).await;
    if !fetched.is_empty() {
        let save = fetched.clone();
        if let Err(e) = blocking(store, move |s| s.save_played_tracks(&save)).await {
            tracing::warn!("history tracks not completed: {e}");
        }
    }
    top.into_iter()
        .filter_map(|(id, track, plays)| {
            let item = track.or_else(|| fetched.iter().find(|t| t.id == id).cloned())?;
            Some(Counted { item, plays })
        })
        .collect()
}

/// Completes the tracks of old plays outside the ranking (duration, for the listening
/// time). A track not found stays unknown. `false` if TIDAL did not answer for some of them (offline,
/// no session, too many requests): the next visit goes on with what is left.
async fn backfill(tidal: &Arc<TidalClient>, store: &Arc<Store>) -> bool {
    let ids = match blocking(store, |s| s.unknown_tracks(BACKFILL_LIMIT)).await {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!("history unreadable: {e}");
            return false;
        }
    };
    let (mut completed, mut finished) = (0, true);
    for batch in ids.chunks(BACKFILL_BATCH) {
        let Fetched { tracks, unanswered } = fetch_all(tidal, batch).await;
        completed += tracks.len();
        if let Err(e) = blocking(store, move |s| s.save_played_tracks(&tracks)).await {
            tracing::warn!("history tracks not completed: {e}");
        }
        finished &= unanswered == 0;
        // The rest of the list is out of date: the run starts over.
        if backfill_state(|b| *b == Backfill::Running { again: true }) {
            break;
        }
        // Not only when none answered: the tracks already in memory do without TIDAL.
        if unanswered * 2 > batch.len() {
            break;
        }
    }
    tracing::info!(
        "listening history: {completed}/{} tracks completed",
        ids.len()
    );
    finished
}

/// Artists of the ranking, with their picture.
pub(super) async fn artists(
    tidal: &Arc<TidalClient>,
    store: &Arc<Store>,
    span: Span,
    limit: usize,
) -> CmdResult<Vec<Counted<ArtistSummary>>> {
    let top = blocking(store, move |s| s.top_artists(span, limit)).await?;
    Ok(pictured(tidal, store, top).await)
}

/// Artists' pictures: those never requested are requested from TIDAL then
/// stored (a failure leaves the artist without a picture, retried later).
pub(super) async fn pictured(
    tidal: &Arc<TidalClient>,
    store: &Arc<Store>,
    top: Vec<TopArtist>,
) -> Vec<Counted<ArtistSummary>> {
    let missing: Vec<u64> = top
        .iter()
        .filter(|a| !a.picture_known)
        .map(|a| a.artist.id)
        .collect();
    let mut found = HashMap::new();
    if !missing.is_empty() {
        match tidal.artists_by_id(&missing).await {
            Ok(read) => {
                let pictures = known_pictures(&missing, &read);
                found = read.found;
                if let Err(e) = blocking(store, move |s| s.save_artist_pictures(&pictures)).await {
                    tracing::warn!("artist pictures not stored: {e}");
                }
            }
            Err(e) => tracing::debug!("artist pictures unavailable: {e}"),
        }
    }
    top.into_iter()
        .map(|mut a| {
            if let Some(found) = found.get(&a.artist.id) {
                a.artist.picture_url = found.picture_url.clone();
            }
            Counted {
                item: a.artist,
                plays: a.plays,
            }
        })
        .collect()
}

/// Pictures to store among those requested. Artist gone: stored without a picture, like an artist
/// who has none. One that could not be read is requested again next time (#409).
fn known_pictures(requested: &[u64], read: &ArtistsRead) -> Vec<(u64, Option<String>)> {
    requested
        .iter()
        .filter(|id| !read.unread.contains(id))
        .map(|id| {
            let picture = read.found.get(id).and_then(|a| a.picture_url.clone());
            (*id, picture)
        })
        .collect()
}

pub(super) async fn blocking<T: Send + 'static>(
    store: &Arc<Store>,
    f: impl FnOnce(&Store) -> crate::store::Result<T> + Send + 'static,
) -> CmdResult<T> {
    let store = store.clone();
    tauri::async_runtime::spawn_blocking(move || f(&store))
        .await
        .map_err(err)?
        .map_err(err)
}

/// Metadata of the missing tracks (catalog cache, otherwise TIDAL), in small batches. A
/// failure is ignored: the track will be retried at the next opening.
pub(super) async fn fetch(tidal: &Arc<TidalClient>, ids: &[TrackId]) -> Vec<Track> {
    fetch_all(tidal, ids).await.tracks
}

#[derive(Default)]
struct Fetched {
    tracks: Vec<Track>,
    /// Failures that say nothing of the track: no network, no session, TIDAL in trouble.
    unanswered: usize,
}

async fn fetch_all(tidal: &Arc<TidalClient>, ids: &[TrackId]) -> Fetched {
    let mut out = Fetched::default();
    for chunk in ids.chunks(FETCH_PARALLEL) {
        let mut set = tokio::task::JoinSet::new();
        for &id in chunk {
            let tidal = tidal.clone();
            set.spawn(async move { tidal.track(id).await });
        }
        while let Some(result) = set.join_next().await {
            match result {
                Ok(Ok(track)) => out.tracks.push(track),
                Ok(Err(e)) => {
                    tracing::debug!("history track not found: {e}");
                    out.unanswered += usize::from(e.is_unanswered());
                }
                Err(e) => tracing::debug!("task interrupted: {e}"),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods() {
        let now = 1_000 * DAY_MS;
        assert_eq!(StatsPeriod::Week.since(now), 993 * DAY_MS);
        assert_eq!(StatsPeriod::Year.since(now), 635 * DAY_MS);
        assert_eq!(StatsPeriod::All.since(now), 0);
    }

    /// An import or another account during a run: never two at once, and the run starts over (#534).
    #[test]
    fn a_change_of_the_history_during_a_run_starts_it_over() {
        let mut state = Backfill::Idle;
        assert!(state.start());
        assert!(!state.start(), "already running");
        state.history_changed();
        assert!(!state.start(), "still running");
        assert!(state.ended(false));
        assert!(!state.start(), "running again");
        assert!(!state.ended(true));
        assert!(!state.start(), "done");
        state.history_changed();
        assert!(state.start());
        // TIDAL did not answer: the next visit tries again.
        assert!(!state.ended(false));
        assert!(state.start());
    }

    /// Without a session nothing is learnt of the tracks: the completion starts again later instead
    /// of waiting for the next launch (#456).
    #[cfg(desktop)]
    #[tokio::test]
    async fn completing_the_history_starts_again_after_a_failure() {
        let tidal = Arc::new(TidalClient::signed_out());
        let store = Arc::new(Store::in_memory().unwrap());
        assert!(backfill(&tidal, &store).await, "nothing to complete");
        // Received from an older version, without the record of its track.
        let received = r#"{"plays":[{"device":"other","trackId":1,"playedAt":1000}]}"#;
        let received = serde_json::from_str(received).unwrap();
        store.merge_plays(&received, "this").unwrap();
        assert_eq!(fetch_all(&tidal, &[TrackId(1)]).await.unanswered, 1);
        assert!(!backfill(&tidal, &store).await);

        // One already in memory is completed, which says nothing of the other.
        let received = r#"{"plays":[{"device":"other","trackId":2,"playedAt":2000}]}"#;
        let received = serde_json::from_str(received).unwrap();
        store.merge_plays(&received, "this").unwrap();
        tidal.already_read(&crate::jam::testing::track(2));
        assert!(!backfill(&tidal, &store).await);
        assert_eq!(store.unknown_tracks(10).unwrap(), [TrackId(1)]);
    }

    #[test]
    fn an_artist_that_could_not_be_read_is_asked_again() {
        let mut read = ArtistsRead::default();
        let artist = ArtistSummary {
            id: 1,
            name: "A".into(),
            picture_url: Some("url".into()),
        };
        read.found.insert(1, artist);
        read.unread.insert(2);
        // 3 is gone from the catalog.
        let stored = known_pictures(&[1, 2, 3], &read);
        assert_eq!(stored, [(1, Some("url".into())), (3, None)]);
    }
}
