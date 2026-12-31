//! Fake Discord clients for the tests, listening the way real ones do: on a named pipe on Windows, on
//! a socket elsewhere. The names are the tests' own: a Seaglass running on the computer must not
//! connect to them.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use super::ipc::{OP_FRAME, encode, read_frame};

pub fn address(name: &str) -> PathBuf {
    let name = format!("seaglass-{}-{name}", std::process::id());
    if cfg!(windows) {
        PathBuf::from(format!(r"\\.\pipe\{name}"))
    } else {
        std::env::temp_dir().join(name)
    }
}

/// A client that started. As long as `discord` is not called, it takes the connection and says
/// nothing.
pub struct Listener {
    #[cfg(windows)]
    pipe: tokio::net::windows::named_pipe::NamedPipeServer,
    #[cfg(unix)]
    socket: tokio::net::UnixListener,
    #[cfg(unix)]
    _file: SocketFile,
}

/// Removes the socket's file, which outlives its listener.
#[cfg(unix)]
struct SocketFile(PathBuf);

#[cfg(unix)]
impl Drop for SocketFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Listener {
    #[cfg(windows)]
    pub fn new(address: &Path) -> Self {
        let options = tokio::net::windows::named_pipe::ServerOptions::new();
        Self {
            pipe: options.create(address).unwrap(),
        }
    }

    #[cfg(unix)]
    pub fn new(address: &Path) -> Self {
        Self {
            socket: tokio::net::UnixListener::bind(address).unwrap(),
            _file: SocketFile(address.to_owned()),
        }
    }

    /// Waits for Seaglass and answers its handshake, without saying which account it is signed in to.
    pub async fn discord(self) -> Discord {
        self.ready(json!({ "evt": "READY" })).await
    }

    /// The same, signed in to the account `id`.
    pub async fn signed_in(self, id: &str) -> Discord {
        let user = json!({ "id": id, "username": format!("user {id}") });
        self.ready(json!({ "evt": "READY", "data": { "v": 1, "user": user } }))
            .await
    }

    async fn ready(self, ready: Value) -> Discord {
        #[cfg(windows)]
        let mut stream = {
            self.pipe.connect().await.unwrap();
            self.pipe
        };
        #[cfg(unix)]
        let (mut stream, _) = self.socket.accept().await.unwrap();
        read_frame(&mut stream).await.unwrap();
        stream.write_all(&encode(OP_FRAME, &ready)).await.unwrap();
        Discord { stream }
    }
}

/// A client Seaglass is connected to.
pub struct Discord {
    #[cfg(windows)]
    stream: tokio::net::windows::named_pipe::NamedPipeServer,
    #[cfg(unix)]
    stream: tokio::net::UnixStream,
}

impl Discord {
    /// The next activity received.
    pub async fn activity(&mut self) -> Value {
        let mut frame = read_frame(&mut self.stream).await.unwrap();
        assert_eq!(frame.payload["cmd"], "SET_ACTIVITY");
        frame.payload["args"]["activity"].take()
    }

    /// Waits for Seaglass to close the connection.
    pub async fn closed(&mut self) {
        while read_frame(&mut self.stream).await.is_ok() {}
    }
}
