//! Discord's local IPC: named pipe `\\.\pipe\discord-ipc-<n>` on Windows, Unix socket elsewhere.
//! Frames are `opcode (u32 LE) + length (u32 LE) + JSON`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, WriteHalf};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::accounts::User;

const OP_HANDSHAKE: u32 = 0;
pub(super) const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

/// Discord only sends small replies; beyond this, the connection is considered invalid.
const MAX_FRAME: usize = 64 * 1024;
const READY_TIMEOUT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("Discord unreachable: {0}")]
    Io(#[from] std::io::Error),
    #[error("Discord refused the connection: {0}")]
    Refused(String),
    #[error("Discord did not answer")]
    Timeout,
    #[error("connection to Discord closed")]
    Closed,
}

pub struct Frame {
    pub op: u32,
    pub payload: Value,
}

/// Connection established (READY received). Reading runs in a separate task, stopped with the
/// connection: the pipe is only closed once both halves are released, and Discord then clears the
/// presence.
pub struct Connection<S> {
    name: String,
    user: User,
    writer: WriteHalf<S>,
    frames: mpsc::Receiver<Frame>,
    reader: JoinHandle<()>,
    nonce: u64,
}

impl<S> Drop for Connection<S> {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

#[cfg(windows)]
pub type Pipe = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(unix)]
pub type Pipe = tokio::net::UnixStream;

/// Several clients may be running, each with its own pipe: the first free number when it starts.
const PIPES: std::ops::Range<u8> = 0..10;

/// Connection to the Discord client listening at `address`.
pub async fn open(address: &Path, client_id: &str) -> Result<Connection<Pipe>, IpcError> {
    Connection::handshake(open_pipe(address).await?, name(address), client_id).await
}

/// `discord-ipc-<n>` for the log, after the directory of a sandbox: a Discord installed as usual
/// and a Flatpak one can have the same number. The rest of the path stays out, it can hold the
/// user's name.
pub fn name(address: &Path) -> String {
    let file = address.file_name().unwrap_or(address.as_os_str());
    let sandbox = address
        .parent()
        .and_then(|dir| SANDBOXES.into_iter().find(|s| dir.ends_with(s)));
    format!("{}{}", sandbox.unwrap_or_default(), file.to_string_lossy())
}

/// Where a Discord client may be listening, whether there is one or not.
#[cfg(windows)]
pub fn addresses() -> Vec<PathBuf> {
    PIPES
        .map(|i| PathBuf::from(format!(r"\\.\pipe\discord-ipc-{i}")))
        .collect()
}

/// Sockets of the Discord clients. One may be left over from a client that is gone.
#[cfg(unix)]
pub fn addresses() -> Vec<PathBuf> {
    let dir = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "/tmp".to_owned());
    existing(&sockets(&dir))
}

/// Same as `addresses`, off the async workers: it asks the file system about every socket (#548).
pub async fn look() -> Vec<PathBuf> {
    tokio::task::spawn_blocking(addresses)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("Discord clients not looked for: {e}");
            Vec::new()
        })
}

/// The sockets that exist, each once: the usual place is often made a link to the one of the
/// Flatpak sandbox, and the same Discord would get the presence twice (#493).
#[cfg(unix)]
fn existing(sockets: &[String]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for socket in sockets {
        if let Ok(path) = std::fs::canonicalize(socket)
            && !found.contains(&path)
        {
            found.push(path);
        }
    }
    found
}

/// Directories of their own that Flatpak and Snap give Discord, in the usual one (#459). The Flatpak
/// of Vesktop does not move its socket to `app/`: it stays in the directory that Flatpak shows the
/// sandbox as the usual one (#548, README of `flathub/dev.vencord.Vesktop`).
const SANDBOXES: [&str; 4] = [
    "app/com.discordapp.Discord/",
    "app/com.discordapp.DiscordCanary/",
    ".flatpak/dev.vencord.Vesktop/xdg-run/",
    "snap.discord/",
];

/// Sockets of a Discord installed as usual, then from Flatpak and Snap.
#[cfg(any(unix, test))]
fn sockets(dir: &str) -> Vec<String> {
    [""].into_iter()
        .chain(SANDBOXES)
        .flat_map(|sandbox| PIPES.map(move |i| format!("{dir}/{sandbox}discord-ipc-{i}")))
        .collect()
}

#[cfg(windows)]
async fn open_pipe(address: &Path) -> std::io::Result<Pipe> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(address)
}

#[cfg(unix)]
async fn open_pipe(address: &Path) -> std::io::Result<Pipe> {
    Pipe::connect(address).await
}

impl<S: AsyncRead + AsyncWrite + Send + 'static> Connection<S> {
    pub async fn handshake(stream: S, name: String, client_id: &str) -> Result<Self, IpcError> {
        let (mut read, writer) = tokio::io::split(stream);
        let (tx, frames) = mpsc::channel(16);
        let reader = tokio::spawn(async move {
            while let Ok(frame) = read_frame(&mut read).await {
                if tx.send(frame).await.is_err() {
                    break;
                }
            }
        });
        let mut conn = Self {
            name,
            user: User::default(),
            writer,
            frames,
            reader,
            nonce: 0,
        };
        conn.write(OP_HANDSHAKE, &json!({ "v": 1, "client_id": client_id }))
            .await?;
        let first = tokio::time::timeout(READY_TIMEOUT, conn.frames.recv())
            .await
            .map_err(|_| IpcError::Timeout)?
            .ok_or(IpcError::Closed)?;
        match (first.op, first.payload["evt"].as_str()) {
            (OP_FRAME, Some("READY")) => {
                conn.user = User::from_ready(&first.payload);
                Ok(conn)
            }
            _ => Err(IpcError::Refused(message(&first.payload))),
        }
    }

    /// The account Discord is signed in to.
    pub fn user(&self) -> &User {
        &self.user
    }

    /// Replaces the activity (`None` clears it).
    pub async fn set_activity(&mut self, activity: Option<Value>) -> Result<(), IpcError> {
        self.nonce += 1;
        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": self.nonce.to_string(),
        });
        self.write(OP_FRAME, &payload).await
    }

    /// Next frame from Discord (safe in a `select!`); `None`: connection lost.
    pub async fn recv(&mut self) -> Option<Frame> {
        self.frames.recv().await
    }

    /// `PING` gets its `PONG`, an error is logged. `Err`: connection closed by Discord or lost.
    pub async fn handle(&mut self, frame: Frame) -> Result<(), IpcError> {
        match frame.op {
            OP_PING => self.write(OP_PONG, &frame.payload).await,
            OP_CLOSE => Err(IpcError::Refused(message(&frame.payload))),
            _ => {
                if frame.payload["evt"] == "ERROR" {
                    tracing::warn!("Discord ({}): {}", self.name, message(&frame.payload));
                }
                Ok(())
            }
        }
    }

    async fn write(&mut self, op: u32, payload: &Value) -> Result<(), IpcError> {
        let bytes = encode(op, payload);
        let fut = async {
            self.writer.write_all(&bytes).await?;
            self.writer.flush().await?;
            Ok::<_, std::io::Error>(())
        };
        tokio::time::timeout(WRITE_TIMEOUT, fut)
            .await
            .map_err(|_| IpcError::Timeout)??;
        Ok(())
    }
}

fn message(payload: &Value) -> String {
    payload["data"]["message"]
        .as_str()
        .or_else(|| payload["message"].as_str())
        .unwrap_or("unexpected reply")
        .to_owned()
}

pub(super) fn encode(op: u32, payload: &Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

pub(super) async fn read_frame<R: AsyncRead + Unpin>(read: &mut R) -> std::io::Result<Frame> {
    let mut header = [0u8; 8];
    read.read_exact(&mut header).await?;
    let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > MAX_FRAME {
        return Err(std::io::Error::other("frame too long"));
    }
    let mut body = vec![0u8; len];
    read.read_exact(&mut body).await?;
    let payload = serde_json::from_slice(&body).map_err(std::io::Error::other)?;
    Ok(Frame { op, payload })
}

/// Connection to a fake Discord that takes everything and says nothing, with its end.
#[cfg(test)]
pub(super) async fn connected() -> (Connection<tokio::io::DuplexStream>, tokio::io::DuplexStream) {
    let (client, mut discord) = tokio::io::duplex(MAX_FRAME);
    let ready = encode(OP_FRAME, &json!({ "evt": "READY" }));
    discord.write_all(&ready).await.unwrap();
    let conn = Connection::handshake(client, String::new(), "1")
        .await
        .unwrap();
    (conn, discord)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::DuplexStream;

    /// Fake Discord: reads a frame and sends it back, answers with `reply`.
    async fn serve(server: &mut DuplexStream, reply: Option<(u32, Value)>) -> Frame {
        let frame = read_frame(server).await.unwrap();
        if let Some((op, payload)) = reply {
            server.write_all(&encode(op, &payload)).await.unwrap();
        }
        frame
    }

    #[tokio::test]
    async fn handshake_then_activity() {
        let (client, mut server) = tokio::io::duplex(4096);
        let fake = tokio::spawn(async move {
            let hello = serve(
                &mut server,
                Some((OP_FRAME, json!({ "cmd": "DISPATCH", "evt": "READY" }))),
            )
            .await;
            let set = serve(&mut server, Some((OP_PING, json!({ "x": 1 })))).await;
            let pong = serve(&mut server, None).await;
            (hello, set, pong)
        });
        let mut conn = Connection::handshake(client, String::new(), "123")
            .await
            .unwrap();
        conn.set_activity(Some(json!({ "type": 2 }))).await.unwrap();
        let ping = conn.recv().await.unwrap();
        conn.handle(ping).await.unwrap();
        let (hello, set, pong) = fake.await.unwrap();
        assert_eq!(hello.op, OP_HANDSHAKE);
        assert_eq!(hello.payload, json!({ "v": 1, "client_id": "123" }));
        assert_eq!(set.op, OP_FRAME);
        assert_eq!(set.payload["cmd"], "SET_ACTIVITY");
        assert_eq!(set.payload["args"]["activity"], json!({ "type": 2 }));
        assert_eq!(set.payload["args"]["pid"], std::process::id());
        assert_eq!(pong.op, OP_PONG);
        assert_eq!(pong.payload, json!({ "x": 1 }));
    }

    #[test]
    fn looks_into_the_sandboxes_after_the_usual_place() {
        let sockets = sockets("/run/user/1000");
        assert_eq!(sockets.len(), 50);
        assert_eq!(sockets[0], "/run/user/1000/discord-ipc-0");
        assert_eq!(
            sockets[10],
            "/run/user/1000/app/com.discordapp.Discord/discord-ipc-0"
        );
        assert_eq!(
            sockets[30],
            "/run/user/1000/.flatpak/dev.vencord.Vesktop/xdg-run/discord-ipc-0"
        );
        assert_eq!(sockets[49], "/run/user/1000/snap.discord/discord-ipc-9");
    }

    #[test]
    fn the_log_tells_the_clients_apart() {
        let sockets = sockets("/home/someone/run");
        let names = [0, 10, 20, 41].map(|i| name(Path::new(&sockets[i])));
        assert_eq!(names[0], "discord-ipc-0");
        assert_eq!(names[1], "app/com.discordapp.Discord/discord-ipc-0");
        assert_eq!(names[2], "app/com.discordapp.DiscordCanary/discord-ipc-0");
        assert_eq!(names[3], "snap.discord/discord-ipc-1");
        #[cfg(windows)]
        assert_eq!(name(&addresses()[3]), "discord-ipc-3");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_another_socket_counts_once() {
        let dir = std::env::temp_dir().join(format!("seaglass-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
        std::fs::write(path("sandbox"), "").unwrap();
        std::os::unix::fs::symlink(path("sandbox"), path("usual")).unwrap();
        let found = existing(&[path("usual"), path("missing"), path("sandbox")]);
        let sandbox = std::fs::canonicalize(path("sandbox")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, [sandbox]);
    }

    #[tokio::test]
    async fn refused_client_id() {
        let (client, mut server) = tokio::io::duplex(4096);
        tokio::spawn(async move {
            serve(
                &mut server,
                Some((
                    OP_CLOSE,
                    json!({ "code": 4000, "message": "Invalid Client ID" }),
                )),
            )
            .await;
        });
        match Connection::handshake(client, String::new(), "0").await {
            Err(IpcError::Refused(m)) => assert_eq!(m, "Invalid Client ID"),
            _ => panic!("refusal expected"),
        }
    }

    #[tokio::test]
    async fn closed_after_ready() {
        let (client, mut server) = tokio::io::duplex(4096);
        let fake = tokio::spawn(async move {
            serve(&mut server, Some((OP_FRAME, json!({ "evt": "READY" })))).await;
            drop(server);
        });
        let mut conn = Connection::handshake(client, String::new(), "1")
            .await
            .unwrap();
        fake.await.unwrap();
        assert!(conn.recv().await.is_none());
    }
}
