//! Suggestions mixed into a list (#379): asks TIDAL for tracks ahead of time (#437), those that go
//! with the whole playlist (#390) or the radio of the current track, and places one as soon as it
//! is due. When it is, which track is kept and what becomes of it is up to the queue
//! (`queue/suggest.rs`).

use std::collections::HashSet;

use super::actor::{Cmd, Player};
use super::queue::{Offered, Wanted};
use super::settings::SuggestionInterval;
use super::sleep::SleepState;
use crate::content::ContentFilter;
use crate::tidal::cache::TrackCache;
use crate::tidal::models::{RadioSeed, Track, TrackId};
use crate::tidal::{self, TidalError};

/// Once a list has started, nothing more is asked for before this position: tracks skipped one
/// after the other cost no request.
const ASK_FROM: f64 = 5.0;

#[derive(Debug, Default)]
pub(super) struct SuggestionRequests {
    pub(super) every: SuggestionInterval,
    /// Counter against stale responses.
    pub(super) req: u64,
}

impl SuggestionRequests {
    pub(super) fn new(every: SuggestionInterval) -> Self {
        Self { every, req: 0 }
    }
}

impl Player {
    /// To call after each command and engine event: places a suggestion right after the current
    /// track if one is due, then asks for more if some will be missing. A track still loading
    /// counts, so that skipping quickly brings suggestions too (#437); not a queue restored
    /// paused.
    pub(super) fn keep_suggesting(&mut self) {
        if (self.loaded || self.state.loading) && self.takes_suggestion() {
            self.place_suggestion();
            self.ask_for_suggestions();
        }
    }

    /// A suggestion may still be placed after the current track. Once the next track is on its
    /// way to the engine, it stays: a suggestion waits for the track after it rather than
    /// putting the gapless transition at risk.
    fn takes_suggestion(&self) -> bool {
        self.blind.is_none()
            && !self.next.is_loaded()
            && !self.preloading
            // The user chose where it stops: nothing is added before that.
            && !matches!(
                self.state.sleep,
                Some(SleepState::EndOfTrack | SleepState::EndOfContext)
            )
    }

    fn place_suggestion(&mut self) {
        let every = self.suggestions.every.tracks();
        // Offered a while ago: the content filter or the blocked artists may have changed since.
        // One the cache no longer knows could not be shown.
        let filter = ContentFilter::current();
        let allowed = |id| {
            let track = self.tidal.cache.get(id);
            track.is_some_and(|t| filter.allows_track(&t) && self.tidal.still_allows(&t))
        };
        if self.queue.suggest(every, allowed, &mut self.rng) {
            tracing::info!("suggestion placed after {:?}", self.queue.current());
            // The user did not touch the queue: what they just removed can still be put back.
            let undo = self.undo_queue.take();
            self.mark_queue_dirty();
            self.undo_queue = undo;
        }
    }

    fn ask_for_suggestions(&mut self) {
        let heard = self.loaded && !self.is_opening() && self.state.time_pos >= ASK_FROM;
        let every = self.suggestions.every.tracks();
        let Some(Wanted { seed, playlist }) = self.queue.ask_for_suggestions(every, heard) else {
            return;
        };
        self.suggestions.req += 1;
        let (tidal, tx, request) = (self.tidal.clone(), self.tx.clone(), self.suggestions.req);
        let excluded = self.queue.not_to_suggest();
        let handle = tauri::async_runtime::spawn(async move {
            // The content filter (gitea#368) also applies to suggestions.
            let new =
                |tracks| new_recordings(crate::content::filtered(tracks), &excluded, &tidal.cache);
            let for_playlist = async {
                match &playlist {
                    Some(uuid) => tidal.playlist_recommendations(uuid).await.map(new),
                    None => Ok(Vec::new()),
                }
            };
            let radio = async {
                let page = tidal.radio(RadioSeed::Track, seed.0).await?;
                Ok(new(page.tracks))
            };
            let result = first_with_tracks(for_playlist, radio)
                .await
                .map_err(|e| e.to_string());
            let _ = tx
                .send(Cmd::SuggestionsResolved {
                    request,
                    seed,
                    result,
                })
                .await;
        });
        if let Some(prev) = self.suggestion_task.replace(handle) {
            prev.abort();
        }
    }

    /// Without an answer, the list just goes on: a later track asks again.
    pub(super) fn on_suggestions_resolved(
        &mut self,
        request: u64,
        seed: TrackId,
        result: Result<Offered, String>,
    ) {
        if request != self.suggestions.req {
            return;
        }
        match result {
            // `keep_suggesting` places one right after this if it is due.
            Ok(offered) => {
                if self.main_queue_mut().offer_suggestions(seed, offered) {
                    self.pin_queue_tracks();
                }
            }
            Err(e) => tracing::warn!("suggestions from {seed} unavailable: {e}"),
        }
    }

    /// The request on its way, if any, is no longer wanted.
    pub(super) fn cancel_suggestions(&mut self) {
        self.suggestions.req += 1;
        if let Some(task) = self.suggestion_task.take() {
            task.abort();
        }
    }

    /// Suggestions button of the player (#438). On a list that takes none, the choice made before
    /// stays for the next one.
    pub(super) async fn set_suggestions(&mut self, on: bool) {
        let queue = self.main_queue_mut();
        if !queue.takes_suggestions() || queue.suggests() == on {
            return;
        }
        let dropped = queue.set_suggests(on);
        if !on {
            self.cancel_suggestions();
        }
        if dropped {
            self.on_queue_changed().await;
        } else {
            // What plays next is the same: a track already loaded stays.
            self.mark_queue_dirty();
        }
    }
}

/// The tracks that go with the playlist, otherwise the radio: when TIDAL has none, when they were
/// all heard or suggested already, or when it refuses them.
async fn first_with_tracks(
    for_playlist: impl Future<Output = tidal::Result<Vec<TrackId>>>,
    radio: impl Future<Output = tidal::Result<Vec<TrackId>>>,
) -> tidal::Result<Offered> {
    match for_playlist.await {
        Ok(tracks) if !tracks.is_empty() => {
            return Ok(Offered {
                tracks,
                radio: false,
            });
        }
        Ok(_) => {}
        Err(e) if radio_would_fail(&e) => return Err(e),
        Err(e) => tracing::warn!("no suggestions for the playlist, radio instead: {e}"),
    }
    Ok(Offered {
        tracks: radio.await?,
        radio: true,
    })
}

/// The error is not about the playlist: no network, no session, or too many requests already.
fn radio_would_fail(e: &TidalError) -> bool {
    e.is_network()
        || matches!(
            e,
            TidalError::NotLoggedIn
                | TidalError::Api {
                    status: 401 | 429,
                    ..
                }
        )
}

/// Tracks of `offered` that are neither excluded nor another edition of an excluded track (same
/// ISRC, which the queue does not know), nor of a track before them.
fn new_recordings(
    offered: Vec<Track>,
    excluded: &HashSet<TrackId>,
    cache: &TrackCache,
) -> Vec<TrackId> {
    let isrcs: HashSet<&str> = offered.iter().filter_map(|t| t.isrc.as_deref()).collect();
    let mut known = cache.isrcs_among(excluded.iter().copied(), &isrcs);
    offered
        .iter()
        .filter(|t| !excluded.contains(&t.id))
        .filter(|t| t.isrc.as_deref().is_none_or(|isrc| known.insert(isrc)))
        .map(|t| t.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jam::testing::track;

    #[test]
    fn another_edition_of_a_queued_recording_is_not_new() {
        let with_isrc = |id: u64, isrc: Option<&str>| Track {
            isrc: isrc.map(str::to_owned),
            ..track(id)
        };
        let cache = TrackCache::default();
        cache.insert_all(&[
            with_isrc(1, Some("A")),
            with_isrc(2, None),
            with_isrc(3, Some("B")),
        ]);
        // 3 is known, but not excluded.
        let excluded = HashSet::from([1, 2].map(TrackId));
        let offered = vec![
            with_isrc(2, None),
            with_isrc(11, Some("A")),
            with_isrc(12, Some("B")),
            with_isrc(13, None),
            with_isrc(14, Some("B")),
            with_isrc(15, None),
        ];
        assert_eq!(
            new_recordings(offered, &excluded, &cache),
            [TrackId(12), TrackId(13), TrackId(15)]
        );
    }

    fn api(status: u16) -> TidalError {
        TidalError::Api {
            status,
            message: String::new(),
        }
    }

    #[tokio::test]
    async fn the_radio_is_only_asked_when_the_playlist_gives_nothing() {
        let ids = |ids: &[u64]| ids.iter().copied().map(TrackId).collect::<Vec<_>>();
        let offered = |tracks: &[u64], radio| Offered {
            tracks: ids(tracks),
            radio,
        };
        let asked = std::cell::Cell::new(false);
        let radio = || async {
            asked.set(true);
            Ok(ids(&[2]))
        };
        let given = first_with_tracks(async { Ok(ids(&[1])) }, radio()).await;
        assert_eq!(given.unwrap(), offered(&[1], false));
        assert!(!asked.get());

        let given = first_with_tracks(async { Ok(vec![]) }, radio()).await;
        assert_eq!(given.unwrap(), offered(&[2], true));
        assert!(asked.take());

        // An answer about this playlist only.
        for e in [TidalError::Decode("refused".into()), api(404), api(500)] {
            let given = first_with_tracks(async { Err(e) }, radio()).await;
            assert_eq!(given.unwrap(), offered(&[2], true));
            assert!(asked.take());
        }
        // The radio would fail as well: it is left alone.
        let offline = TidalError::AuthUnavailable {
            status: 503,
            message: String::new(),
        };
        for e in [offline, TidalError::NotLoggedIn, api(401), api(429)] {
            let given = first_with_tracks(async { Err(e) }, radio()).await;
            assert!(given.is_err());
            assert!(!asked.get());
        }
    }
}
