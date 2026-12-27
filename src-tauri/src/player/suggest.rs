//! Suggestions mixed into a shuffled list (#379, `PlaybackSettings::shuffle_suggestions`): asks
//! TIDAL for the radio of the current track when one is due. When it is, which track is kept
//! and what becomes of it is up to the queue (`queue/suggest.rs`).

use std::collections::HashSet;

use super::actor::{Cmd, Player};
use super::sleep::SleepState;
use crate::tidal::models::{RadioSeed, Track, TrackId};

/// Nothing is asked for before this position: tracks skipped one after the other cost no request.
const ASK_FROM: f64 = 5.0;

#[derive(Debug, Default)]
pub(super) struct ShuffleSuggestions {
    pub(super) enabled: bool,
    /// Counter against stale responses.
    req: u64,
    /// Track whose radio was already requested: a single request per track, even on failure.
    pub(super) asked: Option<TrackId>,
}

impl ShuffleSuggestions {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }
}

impl Player {
    /// A suggestion may still be placed after the current track. Once the next track is on its
    /// way to the engine, it stays: a suggestion waits for the track after it rather than
    /// putting the gapless transition at risk.
    fn takes_suggestion(&self) -> bool {
        self.suggestions.enabled
            && self.blind.is_none()
            && !self.next.is_loaded()
            && !self.preloading
            // The user chose where it stops: nothing is added before that.
            && !matches!(
                self.state.sleep,
                Some(SleepState::EndOfTrack | SleepState::EndOfContext)
            )
    }

    pub(super) fn maybe_request_suggestion(&mut self) {
        if self.state.time_pos < ASK_FROM || !self.takes_suggestion() {
            return;
        }
        let Some(seed) = self.queue.current() else {
            return;
        };
        if self.suggestions.asked == Some(seed) || !self.queue.wants_suggestion() {
            return;
        }
        self.suggestions.asked = Some(seed);
        self.suggestions.req += 1;
        let (tidal, tx, request) = (self.tidal.clone(), self.tx.clone(), self.suggestions.req);
        let listed = self.queue.referenced_ids();
        let handle = tauri::async_runtime::spawn(async move {
            let result = tidal
                .radio(RadioSeed::Track, seed.0)
                .await
                .map(|page| {
                    // The content filter (gitea#368) also applies to suggestions.
                    let offered = crate::content::filtered(page.tracks);
                    new_recordings(offered, &tidal.cache.get_many(listed))
                })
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

    /// Without an answer, the shuffle just goes on: the next track asks again.
    pub(super) fn on_suggestions_resolved(
        &mut self,
        request: u64,
        seed: TrackId,
        result: Result<Vec<TrackId>, String>,
    ) {
        if request != self.suggestions.req {
            return;
        }
        let tracks = match result {
            Ok(tracks) => tracks,
            Err(e) => {
                tracing::warn!("suggestions from {seed} unavailable: {e}");
                return;
            }
        };
        if self.takes_suggestion() && self.queue.suggest(seed, &tracks, &mut self.rng) {
            tracing::info!("suggestion placed after {seed}");
            self.mark_queue_dirty();
        }
    }

    /// Setting changed: turned off, the pending suggestion goes away.
    pub(super) async fn set_shuffle_suggestions(&mut self, enabled: bool) {
        self.suggestions.enabled = enabled;
        if !enabled && self.main_queue_mut().drop_suggestion() {
            self.on_queue_changed().await;
        }
    }
}

/// Tracks of `offered` that are not another edition of a recording of the queue (same ISRC): the
/// queue itself only knows identifiers.
fn new_recordings(offered: Vec<Track>, queued: &[Track]) -> Vec<TrackId> {
    let known: HashSet<&str> = queued.iter().filter_map(|t| t.isrc.as_deref()).collect();
    offered
        .into_iter()
        .filter(|t| t.isrc.as_deref().is_none_or(|isrc| !known.contains(isrc)))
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
        let queued = [with_isrc(1, Some("A")), with_isrc(2, None)];
        let offered = vec![
            with_isrc(11, Some("A")),
            with_isrc(12, Some("B")),
            with_isrc(13, None),
        ];
        assert_eq!(new_recordings(offered, &queued), [TrackId(12), TrackId(13)]);
    }
}
