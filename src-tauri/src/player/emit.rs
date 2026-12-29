//! What the actor sends out: the state, the queue and toasts to the UI, the state to the system
//! integrations.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::AppHandle;

use super::actor::Player;
use super::blind;
use super::source::PlaySource;
use super::state::QueueView;
use crate::i18n::trf;
#[cfg(not(all(test, desktop)))]
use crate::integrations::scrobble;
use crate::store::Store;
use crate::tidal::models::{RadioSeed, Track, TrackId};

/// Minimum interval between two events that only change `time_pos` (~4 Hz).
const TIME_EMIT_INTERVAL: Duration = Duration::from_millis(250);
/// Number of context tracks sent to the UI in `queue-state`.
const UPCOMING_LIMIT: usize = 50;

/// Where the actor's events go: the app's windows, or a list in the unit tests. One or the other
/// and not both: a test executable that links the app's handle does not start on Windows (it
/// lacks the manifest the window code needs).
#[derive(Clone)]
pub(super) enum Outlet {
    #[cfg(not(all(test, desktop)))]
    App(AppHandle),
    #[cfg(all(test, desktop))]
    Recorded(super::tests::Emitted),
}

impl From<AppHandle> for Outlet {
    #[cfg(not(all(test, desktop)))]
    fn from(app: AppHandle) -> Self {
        Self::App(app)
    }

    #[cfg(all(test, desktop))]
    fn from(_: AppHandle) -> Self {
        unreachable!("the tests build their own outlet")
    }
}

impl Outlet {
    pub(super) fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> tauri::Result<()> {
        match self {
            #[cfg(not(all(test, desktop)))]
            Self::App(app) => tauri::Emitter::emit(app, event, payload),
            #[cfg(all(test, desktop))]
            Self::Recorded(emitted) => emitted.push(event, payload),
        }
    }

    /// A track really plays: announced to the scrobbling services (gitea#431, #154).
    pub(super) fn now_playing(&self, track: &Track) {
        match self {
            #[cfg(not(all(test, desktop)))]
            Self::App(_) => scrobble::now_playing(track),
            #[cfg(all(test, desktop))]
            Self::Recorded(emitted) => {
                let _ = emitted.push("scrobble-now", track);
            }
        }
    }

    /// A track was listened to enough to be scrobbled.
    pub(super) fn listened(&self, store: &Store, track: &Track, started_at: i64) {
        match self {
            #[cfg(not(all(test, desktop)))]
            Self::App(_) => scrobble::listened(store, track, started_at),
            #[cfg(all(test, desktop))]
            Self::Recorded(emitted) => {
                let _ = (store, started_at);
                let _ = emitted.push("scrobble-listened", track);
            }
        }
    }
}

#[derive(Clone, Serialize)]
struct Toast {
    level: &'static str,
    message: String,
    /// Refusal by the player (easter egg gitea#399): the UI may dress it up per theme, the
    /// message stays this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<&'static str>,
}

impl Player {
    /// The user's queue, the one set aside during a blind test (gitea#434).
    pub(super) fn queue_view(&self) -> QueueView {
        let queue = self.main_queue();
        let upcoming = self
            .tidal
            .cache
            .get_many(queue.upcoming_context(UPCOMING_LIMIT));
        // A track missing from the cache is left out: the mark must not move to the next one.
        let suggested_next = queue
            .suggestion()
            .is_some_and(|id| upcoming.first().is_some_and(|t| t.id == id));
        QueueView {
            manual: self.tidal.cache.get_many(queue.manual()),
            upcoming,
            radio: queue.radio().and_then(|id| self.tidal.cache.get(id)),
            source: self.play_source(),
            suggested_now: queue.suggestion_playing(),
            suggested_from: self.suggested_from(),
            suggested_next,
        }
    }

    /// "Playing from" (gitea#124): the automatic radio if the current track comes from it, else
    /// the source given with the context.
    fn play_source(&self) -> Option<PlaySource> {
        let queue = self.main_queue();
        match queue.radio_playing() {
            Some(seed) => self.radio_source(seed),
            None => queue.source().cloned(),
        }
    }

    /// "Suggested while playing" (#476): the list the current suggestion was made for.
    fn suggested_from(&self) -> Option<PlaySource> {
        let queue = self.main_queue();
        match queue.radio() {
            Some(seed) if queue.suggested_here() => self.radio_source(seed),
            _ => queue.suggested_from().cloned(),
        }
    }

    /// The automatic radio of the track `seed`.
    fn radio_source(&self, seed: TrackId) -> Option<PlaySource> {
        self.tidal.cache.get(seed).map(|track| PlaySource::Radio {
            seed: RadioSeed::Track,
            id: seed.0,
            title: trf!("Radio de {}", "{} radio", track.title),
        })
    }

    pub(super) fn emit(&mut self) {
        let playing = self.blind.is_some();
        let queue = self.main_queue();
        let (shuffle, repeat) = (queue.shuffle(), queue.repeat());
        let (suggestions, only_for) = (queue.suggests(), queue.suggestions_only_for());
        let s = &mut self.state;
        s.shuffle = shuffle;
        s.suggestions = suggestions;
        s.suggestions_only_for = only_for;
        s.repeat = repeat;
        // Blind test: Previous replays the clip, Next skips the round.
        s.has_previous = playing || self.queue.has_previous();
        s.has_next = playing || self.queue.peek_next().is_some();
        s.blind_test = playing;
        s.next_ready = self.next.is_loaded();
        s.soundtrack = s
            .track
            .as_ref()
            .is_some_and(|t| crate::tidal::soundtracks::is_soundtrack(t.album.id));

        let blind_changed = std::mem::take(&mut self.blind_dirty);
        if blind_changed {
            self.emit_blind_test();
        }
        let queue_changed = self.queue_dirty;
        if self.queue_dirty {
            self.queue_dirty = false;
            if let Err(e) = self.outlet.emit("queue-state", self.queue_view()) {
                tracing::warn!("emitting queue-state: {e}");
            }
        }
        let force = std::mem::take(&mut self.state_changed);
        // Without the track while a blind test round is not revealed (gitea#434).
        let state = blind::public_state(&self.state, self.masks_track());
        let time_only = self.emitted.differs_only_by_time(&state);
        let state_differs = *state != self.emitted;
        if force || queue_changed || blind_changed || (state_differs && !time_only) {
            self.changes.send_modify(|v| *v = v.wrapping_add(1));
        }
        if !state_differs || (time_only && !force && self.last_emit.elapsed() < TIME_EMIT_INTERVAL)
        {
            return;
        }
        if let Err(e) = self.outlet.emit("player-state", &*state) {
            tracing::warn!("emitting player-state: {e}");
        }
        self.observers.notify(&state);
        if time_only {
            self.emitted.time_pos = state.time_pos;
            self.emitted.cached = state.cached;
        } else {
            self.emitted = state.into_owned();
        }
        self.last_emit = Instant::now();
    }

    pub(super) fn toast(&self, level: &'static str, message: String) {
        self.toast_kind(level, None, message);
    }

    /// Toast of a named refusal (`unplayable`, `stopped`), see `Toast::kind`.
    pub(super) fn toast_kind(
        &self,
        level: &'static str,
        kind: Option<&'static str>,
        message: String,
    ) {
        tracing::warn!("{message}");
        let _ = self.outlet.emit(
            "toast",
            Toast {
                level,
                message,
                kind,
            },
        );
    }
}
