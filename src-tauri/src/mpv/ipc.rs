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

    /// Accepts or refuses each command in turn, as `answers` says.
    #[cfg(test)]
    pub fn answering<const N: usize>(answers: [bool; N]) -> Self {
        let (tx, mut rx) = mpsc::channel::<Request>(32);
        tokio::spawn(async move {
            for accepted in answers {
                let Some(req) = rx.recv().await else { return };
                let _ = req.reply.send(if accepted {
                    Ok(Value::Null)
                } else {
                    Err(MpvError::Command("refused".into()))
                });
            }
        });
        Self { tx }
    }
}

/// Connects to mpv's pipe (which mpv takes a moment to create), then observes the properties.
/// Gives up at once when `exited` says that mpv stopped (#455): no pipe will come.
pub async fn connect(
    events_tx: mpsc::Sender<MpvEvent>,
    pipe_name: &str,
    exited: impl Fn() -> bool,
) -> Result<MpvHandle> {
    let pipe = open_pipe(pipe_name, exited).await?;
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
        // The only sign that CoreAudio did not reserve a device (`exclusive::refused`).
        if cfg!(target_os = "macos") {
            handle
                .command(vec![json!("request_log_messages"), json!("warn")])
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

async fn open_pipe(name: &str, exited: impl Fn() -> bool) -> Result<Pipe> {
    let mut last_err = None;
    for _ in 0..CONNECT_ATTEMPTS {
        // Asked before the attempt, which is then the last one.
        let exited = exited();
        match open(name).await {
            Ok(pipe) => return Ok(pipe),
            Err(e) => last_err = Some(e),
        }
        if exited {
            tracing::warn!("mpv stopped before its pipe opened");
            break;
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
    let mut write_closed = false;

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
                // Nothing more is written after a refused write.
                write_closed = write_closed || writer.write_all(line.as_bytes()).await.is_err();
                if write_closed {
                    // mpv is gone, but what it said before is still in the pipe: the loop goes
                    // on to its end, which comes right after (#391).
                    let _ = req.reply.send(Err(MpvError::Closed));
                } else {
                    pending.insert(id, req.reply);
                }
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
    // Commands now fail at once. The reader of the events sends some too: waiting for a reply
    // nobody will give, it would not make room in the channel for the events below.
    drop(requests);
    for (_, reply) in pending.drain() {
        let _ = reply.send(Err(MpvError::Closed));
    }
    // What mpv said before it stopped, in the same order as above: `select!` may have read the
    // end of the pipe before sending any of it (#391).
    let last = pending_events
        .into_iter()
        .chain(latest_pos)
        .chain(latest_cache)
        .chain([MpvEvent::Disconnected]);
    for ev in last {
        if events_tx.send(ev).await.is_err() {
            break;
        }
    }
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

    /// The pipe closes while the channel is full: what was read before goes out first, in
    /// order (#391).
    #[tokio::test]
    async fn the_last_events_go_out_before_disconnected() {
        let (client_pipe, mut server_pipe) = tokio::io::duplex(4096);
        let (events_tx, mut events_rx) = mpsc::channel(1);
        let (_tx, rx) = mpsc::channel(8);
        let task = tokio::spawn(io_task(client_pipe, rx, events_tx));

        let lines = [
            json!({"event": "property-change", "id": 1, "name": "playlist-pos", "data": 0}),
            json!({"event": "property-change", "id": 2, "name": "time-pos", "data": 205.0}),
            json!({"event": "property-change", "id": 1, "name": "playlist-pos", "data": 1}),
            json!({"event": "property-change", "id": 2, "name": "time-pos", "data": 0.5}),
            json!({"event": "property-change", "id": 11, "name": "demuxer-cache-time", "data": 9.0}),
        ];
        for line in lines {
            server_pipe
                .write_all(format!("{line}\n").as_bytes())
                .await
                .unwrap();
        }
        drop(server_pipe);

        let mut events = Vec::new();
        while let Some(ev) = events_rx.recv().await {
            events.push(ev);
        }
        assert_eq!(
            events,
            [
                MpvEvent::Property(Property::PlaylistPos(Some(0))),
                MpvEvent::Property(Property::TimePos(Some(205.0))),
                MpvEvent::Property(Property::PlaylistPos(Some(1))),
                MpvEvent::Property(Property::TimePos(Some(0.5))),
                MpvEvent::Property(Property::DemuxerCacheTime(Some(9.0))),
                MpvEvent::Disconnected,
            ]
        );
        task.await.unwrap();
    }

    /// A command refused because mpv has just stopped does not lose what mpv said before
    /// (#391). Several rounds: `select!` takes the command first two times out of three (its
    /// start is drawn among the three branches, and the disabled one falls through to it).
    #[tokio::test]
    async fn a_refused_command_does_not_lose_the_last_events() {
        for _ in 0..50 {
            let (client_pipe, mut server_pipe) = tokio::io::duplex(4096);
            let (events_tx, mut events_rx) = mpsc::channel(8);
            let (tx, rx) = mpsc::channel(8);
            let task = tokio::spawn(io_task(client_pipe, rx, events_tx));
            let handle = MpvHandle { tx };
            server_pipe
                .write_all(b"{\"event\": \"file-loaded\"}\n")
                .await
                .unwrap();
            drop(server_pipe);

            let reply = handle.command(json!(["stop"])).await;
            assert!(matches!(reply, Err(MpvError::Closed)));
            assert_eq!(events_rx.recv().await, Some(MpvEvent::FileLoaded));
            assert_eq!(events_rx.recv().await, Some(MpvEvent::Disconnected));
            task.await.unwrap();
        }
    }

    /// The last events wait for room in a channel nobody reads: commands fail at once all the
    /// same, and the task ends with the reader (#391).
    #[tokio::test]
    async fn a_full_channel_holds_neither_commands_nor_the_end() {
        let (client_pipe, mut server_pipe) = tokio::io::duplex(4096);
        let (events_tx, events_rx) = mpsc::channel(1);
        let (tx, rx) = mpsc::channel(8);
        let task = tokio::spawn(io_task(client_pipe, rx, events_tx));
        let handle = MpvHandle { tx };

        for _ in 0..3 {
            server_pipe
                .write_all(b"{\"event\": \"file-loaded\"}\n")
                .await
                .unwrap();
        }
        drop(server_pipe);

        let limit = Duration::from_secs(2);
        // The first one is taken by the loop, the second comes after its end.
        for _ in 0..2 {
            let reply = tokio::time::timeout(limit, handle.command(json!(["stop"])))
                .await
                .expect("command held by the full channel");
            assert!(matches!(reply, Err(MpvError::Closed)));
        }
        assert!(!task.is_finished());
        drop(events_rx);
        tokio::time::timeout(limit, task)
            .await
            .expect("task held by the full channel")
            .unwrap();
    }
}
