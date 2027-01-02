//! The relay's listener: TCP connections that do not wait forever for a client.
//!
//! `axum::serve` has no write timeout: a client that asks for an answer, or for a state stream, and
//! never reads it would hold its memory until TCP gives up, if it ever does. And a WebSocket cannot
//! limit its first message apart from the next ones. Both are done here, under HTTP.

use std::future::Future;
use std::io::{self, IoSlice};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::extract::connect_info::Connected;
use axum::serve::IncomingStream;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpSocket, TcpStream, lookup_host};
use tokio::time::{Instant, Sleep};

/// Buffers of each connection in the kernel, which count in the container's memory too. Left alone,
/// Linux lets them grow to several MiB each, out of every budget of the relay. Caddy is on the same
/// machine: the throughput does not need more.
const SOCKET_BUFFER: u32 = 128 * 1024;

const UNLIMITED: usize = usize::MAX;

/// Listens on `bind`, with bounded buffers (accepted connections inherit them on Linux).
pub async fn listen(bind: &str) -> io::Result<TcpListener> {
    listen_on(lookup_host(bind).await?)
}

/// The first of `addrs` that can be listened on, as `TcpListener::bind` does: `localhost` may give an
/// IPv6 address first where there is no IPv6.
fn listen_on(addrs: impl Iterator<Item = SocketAddr>) -> io::Result<TcpListener> {
    let mut failed = io::Error::new(io::ErrorKind::InvalidInput, "no address to listen on");
    for addr in addrs {
        match listen_at(addr) {
            Ok(listener) => return Ok(listener),
            Err(e) => failed = e,
        }
    }
    Err(failed)
}

fn listen_at(addr: SocketAddr) -> io::Result<TcpListener> {
    let socket = if addr.is_ipv4() {
        TcpSocket::new_v4()?
    } else {
        TcpSocket::new_v6()?
    };
    // As `TcpListener::bind` does: a restart does not wait for the old connections.
    #[cfg(unix)]
    socket.set_reuseaddr(true)?;
    socket.set_send_buffer_size(SOCKET_BUFFER)?;
    socket.set_recv_buffer_size(SOCKET_BUFFER)?;
    socket.bind(addr)?;
    socket.listen(1024)
}

/// Other end of a connection (`ConnectInfo`).
#[derive(Debug, Clone)]
pub struct Peer {
    pub addr: SocketAddr,
    /// Bytes this connection may still send, `UNLIMITED` but before a `Hello`.
    allowance: Arc<AtomicUsize>,
}

impl Peer {
    pub fn at(addr: SocketAddr) -> Self {
        Self {
            addr,
            allowance: Arc::new(AtomicUsize::new(UNLIMITED)),
        }
    }

    /// The connection breaks if more than `bytes` come from it.
    pub fn limit(&self, bytes: usize) {
        self.allowance.store(bytes, Ordering::Relaxed);
    }

    pub fn unlimit(&self) {
        self.allowance.store(UNLIMITED, Ordering::Relaxed);
    }
}

impl Connected<IncomingStream<'_, Listener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, Listener>) -> Self {
        stream.remote_addr().clone()
    }
}

pub struct Listener {
    pub inner: TcpListener,
    /// A connection whose client takes nothing for this long is cut.
    pub stall: Duration,
}

impl axum::serve::Listener for Listener {
    type Io = Connection;
    type Addr = Peer;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (tcp, addr) = axum::serve::Listener::accept(&mut self.inner).await;
        let peer = Peer::at(addr);
        let connection = Connection {
            tcp,
            stall: self.stall,
            stalled: None,
            allowance: Arc::clone(&peer.allowance),
        };
        (connection, peer)
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.inner.local_addr().map(Peer::at)
    }
}

pub struct Connection {
    tcp: TcpStream,
    stall: Duration,
    /// Runs while a write waits for the client to take something.
    stalled: Option<Pin<Box<Sleep>>>,
    allowance: Arc<AtomicUsize>,
}

impl Connection {
    /// Passes on the result of a write, unless it has been waiting for too long.
    fn written(
        &mut self,
        cx: &mut Context<'_>,
        result: Poll<io::Result<usize>>,
    ) -> Poll<io::Result<usize>> {
        if result.is_ready() {
            self.stalled = None;
            return result;
        }
        let deadline = Instant::now() + self.stall;
        let stalled = self
            .stalled
            .get_or_insert_with(|| Box::pin(tokio::time::sleep_until(deadline)));
        ready!(stalled.as_mut().poll(cx));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        ready!(Pin::new(&mut self.tcp).poll_read(cx, buf))?;
        let read = buf.filled().len() - before;
        // Only this connection's task reads and sets it: no update is lost in between.
        let left = self.allowance.load(Ordering::Relaxed);
        if left != UNLIMITED {
            let Some(left) = left.checked_sub(read) else {
                return Poll::Ready(Err(io::ErrorKind::InvalidData.into()));
            };
            self.allowance.store(left, Ordering::Relaxed);
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.tcp).poll_write(cx, buf);
        self.written(cx, result)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.tcp).poll_write_vectored(cx, bufs);
        self.written(cx, result)
    }

    /// Without it, the HTTP server would copy the answers, out of `pool::bytes_holding`.
    fn is_write_vectored(&self) -> bool {
        self.tcp.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    #[tokio::test]
    async fn a_limited_connection_breaks_past_its_limit() {
        for (sent, read) in [(10, true), (11, false)] {
            let mut listener = Listener {
                inner: listen("127.0.0.1:0").await.unwrap(),
                stall: Duration::from_secs(5),
            };
            let addr = listener.inner.local_addr().unwrap();
            let mut client = TcpStream::connect(addr).await.unwrap();
            let (mut connection, peer) = axum::serve::Listener::accept(&mut listener).await;
            peer.limit(10);
            client.write_all(&vec![b'a'; sent]).await.unwrap();
            let mut first = vec![0; sent];
            let result = connection.read_exact(&mut first).await;
            assert_eq!(result.is_ok(), read, "{sent} bytes");
            if read {
                // The limit is gone with `unlimit`, all of it used or not.
                peer.unlimit();
                client.write_all(b"more").await.unwrap();
                connection.read_exact(&mut first[..4]).await.unwrap();
            }
        }
    }

    #[tokio::test]
    async fn the_next_address_is_tried() {
        // Of no machine (RFC 5737).
        let elsewhere = SocketAddr::from(([192, 0, 2, 1], 0));
        let here = SocketAddr::from(([127, 0, 0, 1], 0));
        let listener = listen_on([elsewhere, here].into_iter()).unwrap();
        assert_eq!(listener.local_addr().unwrap().ip(), here.ip());
        assert!(listen_on([elsewhere].into_iter()).is_err());
        assert!(listen_on(std::iter::empty()).is_err());
    }

    /// Only Linux, where the relay runs, hands the buffers down to accepted connections.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn accepted_connections_have_bounded_buffers() {
        let listener = listen("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (client, accepted) = tokio::join!(TcpStream::connect(addr), listener.accept());
        let _client = client.unwrap();
        let socket = TcpSocket::from_std_stream(accepted.unwrap().0.into_std().unwrap());
        // Linux doubles what it is given, for its own bookkeeping.
        assert!(socket.send_buffer_size().unwrap() <= 2 * SOCKET_BUFFER);
        assert!(socket.recv_buffer_size().unwrap() <= 2 * SOCKET_BUFFER);
    }
}
