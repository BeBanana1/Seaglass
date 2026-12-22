//! TIDAL matches for the tracks of an imported playlist (gitea#328). Measured on 2026-11-12:
//! `tracks?isrc=` ~0.09 s per track with 4 in flight, `search` ~0.75 s in series, no 429 over ~670
//! requests in 5 min. A request that fails for now (429, 5xx, network) gives a pause and a new
//! attempt; a track that still fails is set apart and the import goes on (#292).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use super::matching::{rank_editions, rank_tracks, verdict};
use super::playlists::Entry;
use crate::i18n::tr;
use crate::tidal::models::Track;
use crate::tidal::{TidalClient, TidalError, try_join_bounded};

/// TIDAL requests in flight at most (same bound as the paging).
const IN_FLIGHT: usize = 4;
const SEARCH_LIMIT: u32 = 30;
/// Pause before the first new attempt, longer for the next ones.
const BACKOFF: Duration = Duration::from_secs(2);
const RETRIES: u32 = 2;
/// Tracks failed in a row past which the import stops: TIDAL or the network is down, and each
/// of up to 500 tracks would wait for its own attempts.
const MAX_FAILED_IN_A_ROW: usize = 2 * IN_FLIGHT;

/// A track of the original playlist and what matches it on TIDAL.
#[derive(Debug, Clone)]
pub struct Matched {
    pub entry: Entry,
    /// `None`: nothing similar, or not looked up (`failed`).
    pub track: Option<Track>,
    /// Title, artist and duration agree (or same ISRC).
    pub sure: bool,
    /// The search failed, even after new attempts: nothing is known of this track.
    pub failed: bool,
}

/// A track found, and whether the match is sure.
type Found = Option<(Track, bool)>;

/// Looks for each track, `IN_FLIGHT` at a time, in the playlist's order. `progress` receives the
/// number of tracks processed; `cancelled` stops everything (new import).
pub async fn match_all(
    tidal: &TidalClient,
    entries: Vec<Entry>,
    progress: &(dyn Fn(usize) + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Matched>, String> {
    look_up_all(
        entries,
        |entry| find(tidal, entry, cancelled),
        progress,
        cancelled,
    )
    .await
}

/// `match_all` over any search. An error of one track only sets it apart, unless the session is
/// lost, `MAX_FAILED_IN_A_ROW` tracks fail in a row, or none could be looked up.
async fn look_up_all<F, Fut>(
    entries: Vec<Entry>,
    find: F,
    progress: &(dyn Fn(usize) + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Matched>, String>
where
    F: Fn(Entry) -> Fut,
    Fut: Future<Output = (Entry, Result<Found, TidalError>)>,
{
    let done = AtomicUsize::new(0);
    let in_a_row = AtomicUsize::new(0);
    let any_answer = AtomicBool::new(false);
    let last_error = Mutex::new(None);
    let count = entries.len();
    // Futures built in a loop (see `paging.rs`: inference of `Send`).
    let mut futures = Vec::with_capacity(count);
    for entry in entries {
        let (find, done, in_a_row) = (&find, &done, &in_a_row);
        let (any_answer, last_error) = (&any_answer, &last_error);
        futures.push(async move {
            let stop = || Err(tr("import annulé", "import cancelled").to_owned());
            if cancelled() {
                return stop();
            }
            // Nothing to ask TIDAL: not an answer, which would hide an outage.
            let asked = isrc(&entry).is_some() || !entry.wanted.title.trim().is_empty();
            let (entry, result) = if asked {
                find(entry).await
            } else {
                (entry, Ok(None))
            };
            if cancelled() {
                return stop();
            }
            let processed = done.fetch_add(1, Ordering::Relaxed) + 1;
            let (found, failed) = match result {
                Ok(found) => {
                    if asked {
                        any_answer.store(true, Ordering::Relaxed);
                        in_a_row.store(0, Ordering::Relaxed);
                    }
                    (found, false)
                }
                Err(e @ TidalError::NotLoggedIn) => return Err(e.to_string()),
                Err(e) => {
                    let failures = in_a_row.fetch_add(1, Ordering::Relaxed) + 1;
                    if failures >= MAX_FAILED_IN_A_ROW {
                        return Err(e.to_string());
                    }
                    tracing::warn!("import: a track could not be looked up: {e}");
                    if let Ok(mut last) = last_error.lock() {
                        *last = Some(e.to_string());
                    }
                    (None, true)
                }
            };
            progress(processed);
            let (track, sure) = found.map_or((None, false), |(track, sure)| (Some(track), sure));
            Ok(Matched {
                entry,
                track,
                sure,
                failed,
            })
        });
    }
    let matched = try_join_bounded(futures, IN_FLIGHT).await?;
    match last_error.into_inner() {
        Ok(Some(e)) if !any_answer.into_inner() => Err(e),
        _ => Ok(matched),
    }
}

async fn find(
    tidal: &TidalClient,
    entry: Entry,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> (Entry, Result<Found, TidalError>) {
    let found = find_track(tidal, &entry, cancelled).await;
    (entry, found)
}

fn isrc(entry: &Entry) -> Option<&str> {
    entry
        .isrc
        .as_deref()
        .filter(|i| i.len() == 12 && i.chars().all(|c| c.is_ascii_alphanumeric()))
}

async fn find_track(
    tidal: &TidalClient,
    entry: &Entry,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Found, TidalError> {
    let wanted = &entry.wanted;
    if let Some(isrc) = isrc(entry) {
        let found = retry(BACKOFF, cancelled, || tidal.tracks_by_isrc(isrc)).await?;
        if let Some(track) = rank_editions(found, wanted.album.as_deref())
            .into_iter()
            .next()
        {
            return Ok(Some((track, true)));
        }
    }
    if wanted.title.trim().is_empty() {
        return Ok(None);
    }
    let query = wanted.query();
    let results = retry(BACKOFF, cancelled, || tidal.search(&query, SEARCH_LIMIT)).await?;
    Ok(rank_tracks(results.tracks, wanted)
        .into_iter()
        .next()
        .and_then(|t| verdict(&t, wanted).map(|sure| (t, sure))))
}

/// Tries again after a pause when the failure is only for now, `RETRIES` times at most, and no
/// more once the import is `cancelled`.
async fn retry<T, F, Fut>(
    pause: Duration,
    cancelled: &(dyn Fn() -> bool + Sync),
    call: F,
) -> Result<T, TidalError>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T, TidalError>>,
{
    let mut attempt = 0;
    loop {
        match call().await {
            Err(e) if attempt < RETRIES && for_now(&e) && !cancelled() => {
                attempt += 1;
                tokio::time::sleep(pause * attempt).await;
                if cancelled() {
                    return Err(e);
                }
            }
            other => return other,
        }
    }
}

/// Rate limit, server error or network failure: the same request may work in a moment.
fn for_now(e: &TidalError) -> bool {
    e.is_network()
        || matches!(e, TidalError::Api { status, .. } if *status == 429 || *status >= 500)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use super::*;

    fn api(status: u16) -> TidalError {
        TidalError::Api {
            status,
            message: String::new(),
        }
    }

    fn entries(n: usize) -> Vec<Entry> {
        let entry = |i: usize| {
            let mut entry = Entry::default();
            entry.wanted.title = i.to_string();
            entry
        };
        (0..n).map(entry).collect()
    }

    /// Imports `n` tracks whose search gives `result(position)`.
    async fn import(
        n: usize,
        result: impl Fn(usize) -> Result<Found, TidalError>,
    ) -> Result<Vec<Matched>, String> {
        let find = |entry: Entry| {
            let found = result(entry.wanted.title.parse().unwrap());
            async move { (entry, found) }
        };
        look_up_all(entries(n), find, &|_| {}, &|| false).await
    }

    #[tokio::test]
    async fn only_passing_failures_are_tried_again() {
        let calls = AtomicU32::new(0);
        let answer = |failures: u32, status: u16| {
            calls.store(0, Ordering::Relaxed);
            let calls = &calls;
            retry(Duration::ZERO, &|| false, move || {
                let n = calls.fetch_add(1, Ordering::Relaxed);
                async move {
                    if n < failures {
                        Err(api(status))
                    } else {
                        Ok(n)
                    }
                }
            })
        };
        for status in [429, 500, 503] {
            assert_eq!(answer(2, status).await.unwrap(), 2);
            assert!(answer(3, status).await.is_err());
            assert_eq!(calls.load(Ordering::Relaxed), 1 + RETRIES);
        }
        assert!(answer(1, 404).await.is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn a_cancelled_import_asks_nothing_more() {
        let (calls, checks) = (AtomicU32::new(0), AtomicU32::new(0));
        let failing = || {
            calls.fetch_add(1, Ordering::Relaxed);
            async { Err::<(), _>(api(503)) }
        };
        // Before the pause, then during it.
        assert!(retry(Duration::ZERO, &|| true, failing).await.is_err());
        assert_eq!(calls.swap(0, Ordering::Relaxed), 1);
        let during = || checks.fetch_add(1, Ordering::Relaxed) > 0;
        assert!(retry(Duration::ZERO, &during, failing).await.is_err());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn a_track_without_a_title_is_no_answer() {
        let mut list = entries(4);
        list[3].wanted.title = " ".into();
        let down = |entry: Entry| async move { (entry, Err(api(503))) };
        assert!(
            look_up_all(list, down, &|_| {}, &|| false).await.is_err(),
            "nothing could be looked up"
        );
        let mut list = entries(2);
        list[0].wanted.title.clear();
        let fine = |entry: Entry| async move { (entry, Ok(None)) };
        let matched = look_up_all(list, fine, &|_| {}, &|| false).await.unwrap();
        assert!(matched.iter().all(|m| !m.failed));
    }

    #[tokio::test]
    async fn a_failed_track_is_set_apart() {
        let matched = import(30, |i| if i % 10 == 3 { Err(api(503)) } else { Ok(None) })
            .await
            .unwrap();
        let failed: Vec<&str> = matched
            .iter()
            .filter(|m| m.failed)
            .map(|m| m.entry.wanted.title.as_str())
            .collect();
        assert_eq!((matched.len(), failed), (30, vec!["3", "13", "23"]));
    }

    #[tokio::test]
    async fn an_outage_or_a_lost_session_stops_the_import() {
        let asked = AtomicUsize::new(0);
        let down = import(500, |i| {
            asked.fetch_add(1, Ordering::Relaxed);
            if i < 20 { Ok(None) } else { Err(api(503)) }
        });
        assert!(down.await.is_err());
        assert!(asked.load(Ordering::Relaxed) < 20 + MAX_FAILED_IN_A_ROW + IN_FLIGHT);
        // Short playlist, nothing looked up: an error to retry, not a list of failures.
        assert!(import(3, |_| Err(api(503))).await.is_err());
        let signed_out = import(9, |i| {
            if i == 5 {
                Err(TidalError::NotLoggedIn)
            } else {
                Ok(None)
            }
        });
        assert!(signed_out.await.is_err());
    }
}
