//! Fake playback engine of the end-to-end tests (#111): it follows `engine::Op` like mpv
//! would and reports the same `Event`s on a clock, without decoding anything. Every track
//! lasts `LENGTH`; the stream URL is never opened.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc;

use crate::engine::{AudioParams, End, Engine, Event, Op};
use crate::mpv::CacheSize;
use crate::mpv::process::ProcessGuard;

/// Length of every track, in seconds.
const LENGTH: f64 = 120.0;
const TICK: Duration = Duration::from_millis(250);

/// Same fields as mpv's launch (`lib.rs` builds it the same way); nothing is started.
pub struct Launch {
    #[allow(dead_code)]
    pub conf: std::path::PathBuf,
    pub process: Arc<ProcessGuard>,
}

impl Launch {
    pub async fn start(
        &self,
        _cache: CacheSize,
        _audio_device: Option<&str>,
        _exclusive: bool,
        events: mpsc::Sender<Event>,
    ) -> Result<FakeEngine, String> {
        let engine = FakeEngine {
            state: Arc::new(Mutex::new(State::default())),
            events,
        };
        tauri::async_runtime::spawn(engine.clone().clock());
        Ok(engine)
    }

    pub fn may_restart(&self) -> bool {
        !self.process.closing()
    }
}

#[derive(Debug, Default)]
struct State {
    loaded: bool,
    paused: bool,
    next: bool,
    looping: bool,
    position: f64,
    play_id: i64,
}

#[derive(Clone)]
pub struct FakeEngine {
    state: Arc<Mutex<State>>,
    events: mpsc::Sender<Event>,
}

impl FakeEngine {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    async fn emit(&self, events: Vec<Event>) {
        for event in events {
            if self.events.send(event).await.is_err() {
                return;
            }
        }
    }

    /// Moves the position forward while a track plays, then ends or advances it.
    async fn clock(self) {
        loop {
            tokio::time::sleep(TICK).await;
            let events = self.with(|s| step(s, TICK.as_secs_f64()));
            if self.events.is_closed() {
                return;
            }
            self.emit(events).await;
        }
    }
}

impl Engine for FakeEngine {
    async fn apply(&self, op: Op) -> Result<Option<i64>, String> {
        let (play_id, events) = self.with(|s| apply(s, op));
        self.emit(events).await;
        Ok(play_id)
    }
}

fn format() -> AudioParams {
    AudioParams {
        format: "s32".into(),
        samplerate: 44_100,
        channel_count: 2,
    }
}

fn opened(position: f64, play_id: Option<i64>) -> Vec<Event> {
    let mut events = vec![Event::Idle(false)];
    if let Some(id) = play_id {
        events.push(Event::Started(Some(id)));
    }
    events.extend([
        Event::Loaded,
        Event::Duration(Some(LENGTH)),
        Event::Format(Some(format())),
        Event::DeviceFormat(Some(format())),
        Event::Driver(Some("e2e".into())),
        Event::Buffering(false),
        Event::Paused(false),
        Event::Position(Some(position)),
    ]);
    events
}

fn apply(s: &mut State, op: Op) -> (Option<i64>, Vec<Event>) {
    match op {
        Op::Play { start, .. } => {
            let play_id = s.play_id + 1;
            *s = State {
                loaded: true,
                position: start.clamp(0.0, LENGTH),
                play_id,
                ..State::default()
            };
            (Some(play_id), opened(s.position, Some(play_id)))
        }
        Op::Preload { .. } => {
            s.next = s.loaded;
            (None, vec![])
        }
        Op::RemoveNext => {
            s.next = false;
            (None, vec![])
        }
        Op::Stop | Op::Interrupt { .. } => {
            let play_id = s.play_id;
            *s = State {
                play_id,
                ..State::default()
            };
            (
                None,
                vec![
                    Event::Position(None),
                    Event::Duration(None),
                    Event::Idle(true),
                ],
            )
        }
        Op::TogglePause => {
            s.paused = !s.paused;
            (None, vec![Event::Paused(s.paused)])
        }
        Op::SetPaused(paused) => {
            s.paused = paused;
            (None, vec![Event::Paused(paused)])
        }
        Op::Seek(to) if s.loaded => {
            s.position = to.clamp(0.0, LENGTH);
            (None, vec![Event::Position(Some(s.position))])
        }
        Op::LoopCurrent(on) => {
            s.looping = on;
            (None, vec![])
        }
        Op::Seek(_)
        | Op::DropPrevious
        | Op::Volume { .. }
        | Op::CacheSize(_)
        | Op::CurrentFilters(_)
        | Op::PreviewFilters(_)
        | Op::OutputDevice(_)
        | Op::Exclusive(_) => (None, vec![]),
    }
}

fn step(s: &mut State, elapsed: f64) -> Vec<Event> {
    if !s.loaded || s.paused {
        return vec![];
    }
    s.position += elapsed;
    if s.position < LENGTH {
        return vec![Event::Position(Some(s.position))];
    }
    s.position = 0.0;
    if s.looping {
        vec![Event::Position(Some(0.0))]
    } else if s.next {
        s.next = false;
        let mut events = vec![Event::Advanced];
        events.extend(opened(0.0, None));
        events
    } else {
        s.loaded = false;
        vec![Event::Ended(End::Eof), Event::Idle(true)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Filters;

    fn play() -> Op {
        Op::Play {
            url: "http://127.0.0.1:1/t".into(),
            start: 0.0,
            filters: Filters::default(),
        }
    }

    #[test]
    fn a_track_advances_to_the_preloaded_one_then_ends() {
        let mut s = State::default();
        let (play_id, events) = apply(&mut s, play());
        assert_eq!(play_id, Some(1));
        assert!(events.contains(&Event::Started(Some(1))));
        assert!(events.contains(&Event::Loaded));
        apply(
            &mut s,
            Op::Preload {
                url: "u".into(),
                filters: Filters::default(),
                media: None,
            },
        );
        assert_eq!(step(&mut s, 1.0), vec![Event::Position(Some(1.0))]);
        assert_eq!(step(&mut s, LENGTH)[0], Event::Advanced);
        assert_eq!(
            step(&mut s, LENGTH),
            vec![Event::Ended(End::Eof), Event::Idle(true)]
        );
        assert!(step(&mut s, 1.0).is_empty());
    }

    #[test]
    fn pause_stops_the_clock_and_seek_moves_it() {
        let mut s = State::default();
        apply(&mut s, play());
        apply(&mut s, Op::TogglePause);
        assert!(step(&mut s, 1.0).is_empty());
        assert_eq!(
            apply(&mut s, Op::Seek(30.0)),
            (None, vec![Event::Position(Some(30.0))])
        );
        apply(&mut s, Op::SetPaused(false));
        assert_eq!(step(&mut s, 0.5), vec![Event::Position(Some(30.5))]);
    }
}
