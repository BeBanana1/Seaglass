//! Engine of the actor's tests: it notes the operations it is given and reports nothing. The
//! test sends the events itself, in the order it wants to check.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use crate::engine::{Engine, Event, Op};
use crate::mpv::CacheSize;
use crate::mpv::process::ProcessGuard;

#[derive(Default)]
struct Notes {
    ops: Vec<Op>,
    play_id: i64,
    /// Message `Op::Play` is refused with.
    refusal: Option<String>,
}

/// The engine, and the test's view of it (clones share the same notes).
#[derive(Clone, Default)]
pub struct SilentEngine(Arc<Mutex<Notes>>);

impl SilentEngine {
    /// Operations received since the last call.
    pub fn take_ops(&self) -> Vec<Op> {
        std::mem::take(&mut self.0.lock().unwrap().ops)
    }

    /// Id given to the last `Op::Play`.
    pub fn play_id(&self) -> i64 {
        self.0.lock().unwrap().play_id
    }

    /// The next `Op::Play` fails.
    pub fn refuse_play(&self) {
        self.0.lock().unwrap().refusal = Some("refused".into());
    }
}

impl Engine for SilentEngine {
    async fn apply(&self, op: Op) -> Result<Option<i64>, String> {
        let mut notes = self.0.lock().unwrap();
        let play = matches!(op, Op::Play { .. });
        notes.ops.push(op);
        if !play {
            return Ok(None);
        }
        if let Some(refusal) = notes.refusal.take() {
            return Err(refusal);
        }
        notes.play_id += 1;
        Ok(Some(notes.play_id))
    }
}

/// Same fields as mpv's launch (`lib.rs` builds it the same way); nothing is started.
pub struct Launch {
    #[allow(dead_code)]
    pub conf: PathBuf,
    pub process: Arc<ProcessGuard>,
}

impl Launch {
    pub async fn start(
        &self,
        _cache: CacheSize,
        _audio_device: Option<&str>,
        _exclusive: bool,
        _events: mpsc::Sender<Event>,
    ) -> Result<SilentEngine, String> {
        Ok(SilentEngine::default())
    }

    pub fn may_restart(&self) -> bool {
        !self.process.closing()
    }
}
