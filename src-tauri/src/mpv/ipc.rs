//! mpv's JSON IPC client. A single task owns the pipe: it writes the commands, matches
//! the replies by `request_id` and forwards the events.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
#[cfg(unix)]
use tokio::net::UnixStream as Pipe;
#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient as Pipe};
use tokio::sync::{mpsc, oneshot};

use super::events::{self, MpvEvent, OBSERVED, Property};
use super::{MpvError, Result};

const CONNECT_ATTEMPTS: u32 = 50;
const CONNECT_DELAY: Duration = Duration::from_millis(100);

struct Request {
    /// Array of arguments, or object with named arguments (`{"name": "loadfile", …}`).
    command: Value,
    reply: oneshot::Sender<Result<Value>>,
}

#[derive(Clone)]
pub struct MpvHandle {
    tx: mpsc::Sender<Request>,
}

impl MpvHandle {
    /// Sends a command (`["set_property", "pause", true]`…, or an object with named
    /// arguments) and waits for mpv's reply.
    pub async fn command(&self, command: impl Into<Value>) -> Result<Value> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(Request {
                command: command.into(),
                reply,
            })
            .await
            .map_err(|_| MpvError::Closed)?;
        rx.await.map_err(|_| MpvError::Closed)?
    }

    /// Frozen mpv: receives the commands without ever replying (timeout tests, gitea#255).
    #[cfg(test)]
    pub fn unresponsive() -> Self {
        let (tx, mut rx) = mpsc::channel::<Request>(32);
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Some(req) = rx.recv().await {
                held.push(req);
            }
        });
        Self { tx }
    }
}

/// Connects to mpv's pipe (which mpv takes a moment to create), then observes the properties.
pub async fn connect(events_tx: mpsc::Sender<MpvEvent>, pipe_name: &str) -> Result<MpvHandle> {
    let pipe = open_pipe(pipe_name).await?;
    let (tx, rx) = mpsc::channel(32);
    tokio::spawn(io_task(pipe, rx, events_tx));
    let handle = MpvHandle { tx };
    observe(&handle, super::COMMAND_TIMEOUT).await?;
    Ok(handle)
}

/// Observes the properties, within `limit` in all: an mpv that opened its pipe but never
/// answers would otherwise hold the player actor forever, at launch or on a restart (#269).
async fn observe(handle: &MpvHandle, limit: Duration) -> Result<()> {
    let all = async {
        for (id, name) in (1u64..).zip(OBSERVED) {
            handle
                .command(vec![json!("observe_property"), json!(id), json!(name)])
                .await?;
        }
        Ok(())
    };
    tokio::time::timeout(limit, all).await.map_err(|_| {
        MpvError::Connect(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "no answer to observe_property",
        ))
    })?
}

/// Named pipe on Windows; Unix socket elsewhere (Linux CI).
#[cfg(windows)]
async fn open(name: &str) -> std::io::Result<Pipe> {
    ClientOptions::new().open(name)
}

#[cfg(unix)]
async fn open(name: &str) -> std::io::Result<Pipe> {
    Pipe::connect(name).await
}

async fn open_pipe(name: &str) -> Result<Pipe> {
    let mut last_err = None;
    for _ in 0..CONNECT_ATTEMPTS {
        match open(name).await {
            Ok(pipe) => return Ok(pipe),
            Err(e) => last_err = Some(e),
        }
        tokio::time::sleep(CONNECT_DELAY).await;
    }
    Err(MpvError::Connect(last_err.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out")
    })))
}

const MAX_PENDING_EVENTS: usize = 512;

/// `time-pos` and `demuxer-cache-time` are coalesced (only the latest is kept, #166), but
/// they keep their place: any other event first flushes the pending ones, so a position of
/// the previous track never reaches the player after `playlist-pos` (#216).
fn queue_event(
    ev: MpvEvent,
    pending_events: &mut VecDeque<MpvEvent>,
    latest_pos: &mut Option<MpvEvent>,
    latest_cache: &mut Option<MpvEvent>,
) {
    match ev {
        MpvEvent::Property(Property::TimePos(_)) => *latest_pos = Some(ev),
        MpvEvent::Property(Property::DemuxerCacheTime(_)) => *latest_cache = Some(ev),
        ev => {
            for flushed in [latest_pos.take(), latest_cache.take()]
                .into_iter()
                .flatten()
            {
                push_bounded(pending_events, flushed);
            }
            push_bounded(pending_events, ev);
        }
    }
}

fn push_bounded(pending_events: &mut VecDeque<MpvEvent>, ev: MpvEvent) {
    if pending_events.len() >= MAX_PENDING_EVENTS {
        tracing::warn!("mpv event backlog full, dropping oldest event");
        pending_events.pop_front();
    }
    pending_events.push_back(ev);
}

async fn io_task<S>(
    pipe: S,
    mut requests: mpsc::Receiver<Request>,
    events_tx: mpsc::Sender<MpvEvent>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (reader, mut writer) = tokio::io::split(pipe);
    let mut lines = BufReader::new(reader).lines();
    let mut pending: HashMap<u64, oneshot::Sender<Result<Value>>> = HashMap::new();
    let mut pending_events: VecDeque<MpvEvent> = VecDeque::new();
    let mut latest_pos: Option<MpvEvent> = None;
    let mut latest_cache: Option<MpvEvent> = None;
    let mut next_id: u64 = 1;

    loop {
        let has_outbound_event =
            !pending_events.is_empty() || latest_pos.is_some() || latest_cache.is_some();
        tokio::select! {
            req = requests.recv() => {
                let Some(req) = req else { break };
                let id = next_id;
                next_id += 1;
                let mut line = json!({ "command": req.command, "request_id": id }).to_string();
                line.push('\n');
                if writer.write_all(line.as_bytes()).await.is_err() {
                    let _ = req.reply.send(Err(MpvError::Closed));
                    break;
                }
                pending.insert(id, req.reply);
            }
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                    tracing::warn!("unreadable mpv message");
                    continue;
                };
                if let Some(ev) = events::parse(&msg) {
                    queue_event(ev, &mut pending_events, &mut latest_pos, &mut latest_cache);
                } else if let Some(id) = msg.get("request_id").and_then(Value::as_u64)
                    && let Some(reply) = pending.remove(&id)
                {
                    let _ = reply.send(reply_result(msg));
                }
            }
            permit = events_tx.reserve(), if has_outbound_event => {
                let Ok(permit) = permit else { break };
                let Some(ev) = pending_events
                    .pop_front()
                    .or_else(|| latest_pos.take())
                    .or_else(|| latest_cache.take())
                else {
                    continue;
                };
                permit.send(ev);
            }
        }
    }
    for (_, reply) in pending.drain() {
        let _ = reply.send(Err(MpvError::Closed));
    }
    let _ = events_tx.send(MpvEvent::Disconnected).await;
}

fn reply_result(mut msg: Value) -> Result<Value> {
    match msg.get("error").and_then(Value::as_str) {
        Some("success") => Ok(msg.get_mut("data").map(Value::take).unwrap_or(Value::Null)),
        Some(err) => Err(MpvError::Command(err.to_owned())),
        None => Err(MpvError::Command("reply without a status".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An mpv that never answers the observation fails the connection instead of holding the
    /// actor (#269).
    #[tokio::test]
    async fn silent_mpv_fails_the_observation() {
        let start = std::time::Instant::now();
        let result = observe(&MpvHandle::unresponsive(), Duration::from_millis(50)).await;
        assert!(matches!(result, Err(MpvError::Connect(_))));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn command_completes_when_events_channel_is_full() {
        let (client_pipe, server_pipe) = tokio::io::duplex(4096);
        let (events_tx, mut events_rx) = mpsc::channel(1);
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(io_task(client_pipe, rx, events_tx));
        let handle = MpvHandle { tx };

        let (srv_read, mut srv_write) = tokio::io::split(server_pipe);
        tokio::spawn(async move {
            for i in 0..20 {
                let ev = json!({
                    "event": "property-change",
                    "id": 2,
                    "name": "time-pos",
                    "data": i as f64,
                });
                let _ = srv_write.write_all(format!("{ev}\n").as_bytes()).await;
            }
            let mut lines = BufReader::new(srv_read).lines();
            if let Ok(Some(line)) = lines.next_line().await
                && let Ok(req) = serde_json::from_str::<Value>(&line)
                && let Some(id) = req.get("request_id").and_then(Value::as_u64)
            {
                let reply = json!({ "request_id": id, "error": "success", "data": 42 });
                let _ = srv_write.write_all(format!("{reply}\n").as_bytes()).await;
            }
            let _ = srv_write.shutdown().await;
        });

        let reply = tokio::time::timeout(
            Duration::from_secs(2),
            handle.command(vec![json!("get_property"), json!("volume")]),
        )
        .await
        .expect("command deadlocked while events channel was full")
        .unwrap();
        assert_eq!(reply, json!(42));

        // Coalesced TimePos yields at least one TimePos before Disconnected once drained.
        let mut saw_time_pos = false;
        while let Some(ev) = events_rx.recv().await {
            if matches!(ev, MpvEvent::Property(Property::TimePos(_))) {
                saw_time_pos = true;
            }
        }
        assert!(saw_time_pos);
    }

    /// A gapless transition (#216): the last position of track A, read while the channel is
    /// full, must not reach the player after the switch to track B.
    #[tokio::test]
    async fn a_coalesced_position_keeps_its_place_before_the_track_change() {
        let (client_pipe, server_pipe) = tokio::io::duplex(4096);
        let (events_tx, mut events_rx) = mpsc::channel(1);
        let (_tx, rx) = mpsc::channel(8);
        tokio::spawn(io_task(client_pipe, rx, events_tx));

        let (_srv_read, mut srv_write) = tokio::io::split(server_pipe);
        let lines = [
            json!({"event": "property-change", "id": 1, "name": "playlist-pos", "data": 0}),
            json!({"event": "property-change", "id": 2, "name": "time-pos", "data": 205.0}),
            json!({"event": "property-change", "id": 1, "name": "playlist-pos", "data": 1}),
        ];
        for line in lines {
            srv_write
                .write_all(format!("{line}\n").as_bytes())
                .await
                .unwrap();
        }
        // Everything is read before the channel (capacity 1) drains.
        tokio::time::sleep(Duration::from_millis(100)).await;

        let mut events = Vec::new();
        while let Ok(Some(ev)) =
            tokio::time::timeout(Duration::from_millis(200), events_rx.recv()).await
        {
            events.push(ev);
        }
        drop(srv_write);
        let switch = events
            .iter()
            .position(|ev| *ev == MpvEvent::Property(Property::PlaylistPos(Some(1))))
            .expect("track change received");
        let stale = events
            .iter()
            .position(|ev| *ev == MpvEvent::Property(Property::TimePos(Some(205.0))))
            .expect("position received");
        assert!(
            stale < switch,
            "stale position after the track change: {events:?}"
        );
    }
}
