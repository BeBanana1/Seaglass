//! Device tunnels (gitea#430) end to end: a fake PC over WebSocket, its phone over HTTP. Bodies
//! are opaque to the relay: the tests check that they go through intact.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use seaglass_relay::protocol::{FromDevice, ToDevice};
use seaglass_relay::{Config, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const KEY: &str = "cle-de-test";
const ID: &str = "0123456789abcdef0123456789abcdef";
const SECRET: &str = "fedcba9876543210fedcba9876543210";

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start() -> SocketAddr {
    start_with(|_| {}).await
}

async fn start_with(config: impl FnOnce(&mut Config)) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config::new("https://jam.example/", KEY);
    config(&mut cfg);
    tokio::spawn(serve(listener, cfg));
    addr
}

/// Relay that waits for a PC's answer for `ms` only.
async fn start_impatient(ms: u64) -> SocketAddr {
    start_with(|cfg| cfg.device_timeout = Duration::from_millis(ms)).await
}

async fn hello(addr: SocketAddr, id: &str, secret: &str) -> (Socket, ToDevice) {
    let mut request = format!("ws://{addr}/device").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {KEY}").parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let hello = FromDevice::Hello {
        id: id.into(),
        secret: secret.into(),
    };
    socket
        .send(Message::Text(serde_json::to_string(&hello).unwrap().into()))
        .await
        .unwrap();
    let answer = receive(&mut socket).await;
    (socket, answer)
}

async fn receive(socket: &mut Socket) -> ToDevice {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .expect("nothing received from the relay")
            .unwrap()
            .unwrap();
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

/// Answers each packet with its reverse.
fn echo(mut socket: Socket) {
    tokio::spawn(async move {
        while let Some(Ok(message)) = socket.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let Ok(ToDevice::Request { rid, body, .. }) = serde_json::from_str(&text) else {
                continue;
            };
            let reply = FromDevice::Response {
                rid,
                status: 200,
                body: body.chars().rev().collect(),
            };
            let text = serde_json::to_string(&reply).unwrap();
            if socket.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });
}

async fn post(addr: SocketAddr, path: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let out = String::from_utf8(out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (head[9..12].parse().unwrap(), body.to_owned())
}

#[tokio::test]
async fn a_large_packet_goes_through_and_back() {
    let addr = start().await;
    let (socket, ready) = hello(addr, ID, SECRET).await;
    assert_eq!(
        ready,
        ToDevice::Ready {
            url: format!("https://jam.example/d/{ID}")
        }
    );
    echo(socket);
    // Far more than the 2 KiB of Jam calls.
    let packet: String = (0..3_000_000)
        .map(|i| char::from(b'a' + (i % 26) as u8))
        .collect();
    let (status, body) = post(addr, &format!("/d/{ID}"), &packet).await;
    assert_eq!(status, 200);
    assert_eq!(body, packet.chars().rev().collect::<String>());
}

#[tokio::test]
async fn an_absent_device_is_offline() {
    let addr = start().await;
    assert_eq!(post(addr, &format!("/d/{ID}"), "x").await.0, 404);
}

#[tokio::test]
async fn only_the_secret_takes_an_id_back() {
    let addr = start().await;
    let (_first, _) = hello(addr, ID, SECRET).await;
    let (_, refused) = hello(addr, ID, &"0".repeat(32)).await;
    assert!(matches!(refused, ToDevice::Error { .. }), "{refused:?}");
    // The same PC coming back takes the place of its old connection.
    let (again, ready) = hello(addr, ID, SECRET).await;
    assert!(matches!(ready, ToDevice::Ready { .. }));
    echo(again);
    assert_eq!(
        post(addr, &format!("/d/{ID}"), "abc").await,
        (200, "cba".into())
    );
    let (_, bad) = hello(addr, "court", SECRET).await;
    assert!(matches!(bad, ToDevice::Error { .. }));
}

/// Sends only the head of a POST declaring `length` bytes, then reads the answer: the relay
/// must answer without waiting for a body it will not read.
async fn head_only(addr: SocketAddr, path: &str, length: usize) -> u16 {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST {path} HTTP/1.1
Host: x
Content-Length: {length}

"
    );
    s.write_all(head.as_bytes()).await.unwrap();
    let mut out = [0u8; 12];
    tokio::time::timeout(Duration::from_secs(5), s.read_exact(&mut out))
        .await
        .expect("the relay waited for the body")
        .unwrap();
    std::str::from_utf8(&out[9..12]).unwrap().parse().unwrap()
}

#[tokio::test]
async fn bodies_are_not_read_for_an_absent_device() {
    let addr = start().await;
    assert_eq!(
        head_only(addr, &format!("/d/{ID}"), 8 * 1024 * 1024).await,
        404
    );
}

#[tokio::test]
async fn packets_beyond_the_limit_are_refused_unread() {
    let addr = start().await;
    let (socket, _) = hello(addr, ID, SECRET).await;
    echo(socket);
    assert_eq!(
        head_only(addr, &format!("/d/{ID}"), 8 * 1024 * 1024 + 1).await,
        413
    );
}

/// Waits for the relay to close `socket`.
async fn closed(socket: &mut Socket) -> bool {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), socket.next()).await {
            Err(_) => return false,
            Ok(None | Some(Err(_)) | Some(Ok(Message::Close(_)))) => return true,
            Ok(Some(Ok(_))) => {}
        }
    }
}

#[tokio::test]
async fn an_oversized_answer_closes_the_tunnel() {
    let addr = start().await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    let phone = tokio::spawn(async move { post(addr, &format!("/d/{ID}"), "x").await });
    let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
        panic!("no request");
    };
    let reply = FromDevice::Response {
        rid,
        status: 200,
        body: "a".repeat(4 * 1024 * 1024),
    };
    let text = serde_json::to_string(&reply).unwrap();
    let _ = socket.send(Message::Text(text.into())).await;
    assert!(closed(&mut socket).await, "the relay kept the connection");
    phone.abort();
}

#[tokio::test]
async fn a_message_sent_while_idle_does_not_answer_the_next_request() {
    let addr = start().await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    // Nobody asked: not read now, then read and dropped (unknown `rid`) once a request
    // waits, before the real answer. (Request ids only grow: a late answer of the PC to a
    // request that timed out always carries an older one.)
    for rid in [998, 999] {
        let stray = FromDevice::Response {
            rid,
            status: 200,
            body: "stray".into(),
        };
        let text = serde_json::to_string(&stray).unwrap();
        socket.send(Message::Text(text.into())).await.unwrap();
    }
    echo(socket);
    assert_eq!(
        post(addr, &format!("/d/{ID}"), "abc").await,
        (200, "cba".into())
    );
}

#[tokio::test]
async fn calls_without_content_length_are_refused() {
    let addr = start().await;
    let (_socket, _) = hello(addr, ID, SECRET).await;
    let mut s = TcpStream::connect(addr).await.unwrap();
    let head = format!("POST /d/{ID} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    s.write_all(head.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 411 "), "{out}");
}

#[tokio::test]
async fn pre_hello_upgrades_are_bounded() {
    let addr = start().await;
    let mut pending = Vec::new();
    for _ in 0..8 {
        let mut req = format!("ws://{addr}/device").into_client_request().unwrap();
        req.headers_mut()
            .insert("authorization", format!("Bearer {KEY}").parse().unwrap());
        let (ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
        pending.push(ws);
    }
    let mut req = format!("ws://{addr}/device").into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {KEY}").parse().unwrap());
    let err = tokio_tungstenite::connect_async(req).await.unwrap_err();
    assert!(err.to_string().contains("503"), "{err}");
    drop(pending);
}

#[tokio::test]
async fn a_message_cut_halfway_closes_the_tunnel() {
    let addr = start_impatient(500).await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    let phone = tokio::spawn(async move { post(addr, &format!("/d/{ID}"), "x").await });
    assert!(matches!(
        receive(&mut socket).await,
        ToDevice::Request { .. }
    ));
    // Header of a `Text` of 1 MiB (masked with zeros), then all of it but the end.
    let mut frame = vec![0x81, 0x80 | 127];
    frame.extend_from_slice(&(1024u64 * 1024).to_be_bytes());
    frame.extend_from_slice(&[0; 4]);
    frame.resize(frame.len() + 1024 * 1024 - 1, b'a');
    let MaybeTlsStream::Plain(tcp) = socket.get_mut() else {
        panic!("plain connection expected");
    };
    tcp.write_all(&frame).await.unwrap();
    // The phone gave up: the only way to free the half message is to close.
    assert_eq!(phone.await.unwrap().0, 503);
    assert!(closed(&mut socket).await, "the relay kept the half message");
    // The PC comes back at once.
    let (again, ready) = hello(addr, ID, SECRET).await;
    assert!(matches!(ready, ToDevice::Ready { .. }));
    echo(again);
    assert_eq!(
        post(addr, &format!("/d/{ID}"), "abc").await,
        (200, "cba".into())
    );
}

#[tokio::test]
async fn control_frames_do_not_keep_a_silent_pc_connected() {
    let addr = start_impatient(1000).await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    // Calls overlap: at least one always waits, so only the PC's silence closes.
    let phone = tokio::spawn(async move {
        let mut calls = tokio::task::JoinSet::new();
        for _ in 0..20 {
            calls.spawn(async move { post(addr, &format!("/d/{ID}"), "x").await });
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    });
    let started = std::time::Instant::now();
    while socket.send(Message::Pong(Default::default())).await.is_ok()
        && started.elapsed() < Duration::from_secs(3)
    {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let elapsed = started.elapsed();
    phone.abort();
    assert!(elapsed < Duration::from_secs(3), "still open: {elapsed:?}");
}

#[tokio::test]
async fn piled_up_control_frames_are_bounded() {
    let addr = start().await;
    for (frames, answered) in [(60, true), (100, false)] {
        let (mut socket, _) = hello(addr, ID, SECRET).await;
        // Unread while nothing is awaited.
        for _ in 0..frames {
            socket
                .feed(Message::Pong(Default::default()))
                .await
                .unwrap();
        }
        socket.flush().await.unwrap();
        echo(socket);
        let (status, _) = post(addr, &format!("/d/{ID}"), "abc").await;
        assert_eq!(status == 200, answered, "{frames} frames: {status}");
    }
}

#[tokio::test]
async fn a_binary_message_closes_the_tunnel() {
    let addr = start().await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    let phone = tokio::spawn(async move { post(addr, &format!("/d/{ID}"), "x").await });
    receive(&mut socket).await;
    socket
        .send(Message::Binary(vec![0; 9].into()))
        .await
        .unwrap();
    assert!(closed(&mut socket).await);
    // The call fails right away rather than at its timeout.
    let ended = tokio::time::timeout(Duration::from_secs(5), phone).await;
    assert_eq!(ended.unwrap().unwrap().0, 404);
}

#[tokio::test]
async fn packets_that_json_would_lengthen_are_refused() {
    let addr = start().await;
    let (socket, _) = hello(addr, ID, SECRET).await;
    echo(socket);
    for body in ["\u{1}\u{1}", "a\"b", "a\\b"] {
        assert_eq!(post(addr, &format!("/d/{ID}"), body).await.0, 400);
    }
    assert_eq!(post(addr, &format!("/d/{ID}"), "aZ9+/=").await.0, 200);
}

#[tokio::test]
async fn few_tunnels_stay_open_after_a_large_call() {
    let addr = start().await;
    let large = "a".repeat(100_000);
    let id = |i: usize| format!("{i:032x}");
    let mut third = None;
    for i in 0..3 {
        let (mut socket, _) = hello(addr, &id(i), SECRET).await;
        let (path, body) = (format!("/d/{}", id(i)), large.clone());
        let phone = tokio::spawn(async move { post(addr, &path, &body).await.0 });
        let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
            panic!("no request");
        };
        let reply = FromDevice::Response {
            rid,
            status: 200,
            body: "ok".into(),
        };
        let text = serde_json::to_string(&reply).unwrap();
        socket.send(Message::Text(text.into())).await.unwrap();
        // Answered in any case.
        assert_eq!(phone.await.unwrap(), 200);
        if i < 2 {
            echo(socket);
        } else {
            third = Some(socket);
        }
    }
    assert!(closed(&mut third.unwrap()).await, "a third one was kept");
    for i in 0..2 {
        let answer = post(addr, &format!("/d/{}", id(i)), "abc").await;
        assert_eq!(answer, (200, "cba".into()));
    }
}

/// Answers call `rid` with `body`.
async fn answer(socket: &mut Socket, rid: u64, body: &str) {
    let reply = FromDevice::Response {
        rid,
        status: 200,
        body: body.into(),
    };
    let text = serde_json::to_string(&reply).unwrap();
    socket.send(Message::Text(text.into())).await.unwrap();
}

/// The connection that must close after a large answer first lets the PC answer the calls it
/// already has (#457).
#[tokio::test]
async fn a_large_answer_does_not_cut_the_other_calls() {
    let addr = start().await;
    let large = "a".repeat(100_000);
    let id = |i: usize| format!("{i:032x}");
    let call = |i: usize, body: &'static str| {
        let path = format!("/d/{}", id(i));
        tokio::spawn(async move { post(addr, &path, body).await })
    };
    // Two other tunnels take the slots of those that may stay open.
    let mut kept = Vec::new();
    for i in 0..2 {
        let (mut socket, _) = hello(addr, &id(i), SECRET).await;
        let phone = call(i, "x");
        let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
            panic!("no request");
        };
        answer(&mut socket, rid, &large).await;
        assert_eq!(phone.await.unwrap().0, 200);
        kept.push(socket);
    }

    let (mut socket, _) = hello(addr, &id(2), SECRET).await;
    let phones = [call(2, "history"), call(2, "state")];
    let mut rids = Vec::new();
    for _ in 0..2 {
        let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
            panic!("no request");
        };
        rids.push(rid);
    }
    answer(&mut socket, rids[0], &large).await;
    // Longer than it takes to close.
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Came too late: not for this connection, and told without waiting for its end.
    let late = tokio::time::timeout(Duration::from_secs(2), call(2, "late")).await;
    assert_eq!(late.expect("left waiting").unwrap().0, 404);
    answer(&mut socket, rids[1], "ok").await;
    for phone in phones {
        assert_eq!(phone.await.unwrap().0, 200);
    }
    assert!(closed(&mut socket).await);
}

/// Same, but the phone gives up on the call that was left, while others keep coming: the
/// connection does not hold a read slot until its timeout.
#[tokio::test]
async fn an_ending_connection_does_not_outlast_its_phones() {
    let addr = start().await;
    let large = "a".repeat(100_000);
    let id = |i: usize| format!("{i:032x}");
    let mut kept = Vec::new();
    for i in 0..3 {
        let (mut socket, _) = hello(addr, &id(i), SECRET).await;
        let path = format!("/d/{}", id(i));
        let call = |body: &'static str| {
            let path = path.clone();
            tokio::spawn(async move { post(addr, &path, body).await })
        };
        let first = call("history");
        let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
            panic!("no request");
        };
        if i < 2 {
            answer(&mut socket, rid, &large).await;
            assert_eq!(first.await.unwrap().0, 200);
            kept.push(socket);
            continue;
        }
        let left = call("state");
        receive(&mut socket).await;
        answer(&mut socket, rid, &large).await;
        assert_eq!(first.await.unwrap().0, 200);
        let late = [call("late"), call("later")];
        left.abort();
        assert!(closed(&mut socket).await, "still open");
        for late in late {
            assert_eq!(late.await.unwrap().0, 404);
        }
    }
}
