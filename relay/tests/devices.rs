//! Device tunnels (gitea#430) end to end: a fake PC over WebSocket, its phone over HTTP. Bodies
//! are opaque to the relay: the tests check that they go through intact.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use seaglass_relay::protocol::{FromDevice, ToDevice};
use seaglass_relay::{Config, listen, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const KEY: &str = "cle-de-test";
const ID: &str = "0123456789abcdef0123456789abcdef";
const SECRET: &str = "fedcba9876543210fedcba9876543210";

/// Longest packet of a phone.
const MAX_PACKET: usize = 6 * 1024 * 1024;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start() -> SocketAddr {
    start_with(|_| {}).await
}

async fn start_with(config: impl FnOnce(&mut Config)) -> SocketAddr {
    let listener = listen("127.0.0.1:0").await.unwrap();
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

/// Connection of a PC that has not said `hello`; `ip` only counts with `trust_proxy`.
async fn upgrade(addr: SocketAddr, ip: &str) -> Result<Socket, String> {
    let mut request = format!("ws://{addr}/device").into_client_request().unwrap();
    let headers = request.headers_mut();
    headers.insert("authorization", format!("Bearer {KEY}").parse().unwrap());
    headers.insert("x-forwarded-for", ip.parse().unwrap());
    let connected = tokio_tungstenite::connect_async(request).await;
    connected
        .map(|(socket, _)| socket)
        .map_err(|e| e.to_string())
}

async fn hello(addr: SocketAddr, id: &str, secret: &str) -> (Socket, ToDevice) {
    hello_from(addr, "127.0.0.1", id, secret).await
}

async fn hello_from(addr: SocketAddr, ip: &str, id: &str, secret: &str) -> (Socket, ToDevice) {
    let mut socket = upgrade(addr, ip).await.unwrap();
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

/// Call whose answer is not read yet, from a phone at `ip` with a small buffer.
async fn start_post(addr: SocketAddr, ip: &str, path: &str, body: &str) -> TcpStream {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(8 * 1024).unwrap();
    let mut s = socket.connect(addr).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: x\r\nX-Forwarded-For: {ip}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(request.as_bytes()).await.unwrap();
    s
}

async fn post(addr: SocketAddr, path: &str, body: &str) -> (u16, String) {
    post_from(addr, "127.0.0.1", path, body).await
}

async fn post_from(addr: SocketAddr, ip: &str, path: &str, body: &str) -> (u16, String) {
    let mut s = start_post(addr, ip, path, body).await;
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
    assert_eq!(head_only(addr, &format!("/d/{ID}"), MAX_PACKET).await, 404);
}

#[tokio::test]
async fn packets_beyond_the_limit_are_refused_unread() {
    let addr = start().await;
    let (socket, _) = hello(addr, ID, SECRET).await;
    echo(socket);
    assert_eq!(
        head_only(addr, &format!("/d/{ID}"), MAX_PACKET + 1).await,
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
    let addr = start_with(|cfg| cfg.trust_proxy = true).await;
    let mut pending = Vec::new();
    for _ in 0..4 {
        pending.push(upgrade(addr, "192.0.2.1").await.unwrap());
    }
    let refused = upgrade(addr, "192.0.2.1").await.unwrap_err();
    assert!(refused.contains("503"), "{refused}");
    // The other addresses still get in, up to 32 in all.
    for i in 4..32 {
        let ip = format!("192.0.2.{}", i / 4 + 1);
        pending.push(upgrade(addr, &ip).await.unwrap());
    }
    let refused = upgrade(addr, "192.0.2.200").await.unwrap_err();
    assert!(refused.contains("503"), "{refused}");
}

#[tokio::test]
async fn a_first_message_is_short() {
    let addr = start().await;
    let mut socket = upgrade(addr, "127.0.0.1").await.unwrap();
    let text = "a".repeat(1024 * 1024);
    let _ = socket.send(Message::Text(text.into())).await;
    // Sooner than the 5 s a `hello` may take.
    let ended = tokio::time::timeout(Duration::from_secs(3), closed(&mut socket)).await;
    assert_eq!(ended, Ok(true));
    // Only the first one.
    let (socket, _) = hello(addr, ID, SECRET).await;
    echo(socket);
    let large = "a".repeat(1024 * 1024);
    assert_eq!(post(addr, &format!("/d/{ID}"), &large).await.0, 200);
}

/// What the PC's app accepts: 8 MiB, JSON envelope included.
#[tokio::test]
async fn the_longest_packet_does_not_cut_the_pc() {
    let addr = start().await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    let phone = tokio::spawn(async move {
        let packet = "a".repeat(MAX_PACKET);
        post(addr, &format!("/d/{ID}"), &packet).await.0
    });
    let message = loop {
        if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
            break text;
        }
    };
    assert!(message.len() > MAX_PACKET && message.len() < 8 * 1024 * 1024);
    let Ok(ToDevice::Request { rid, .. }) = serde_json::from_str(&message) else {
        panic!("no request");
    };
    answer(&mut socket, rid, "ok").await;
    assert_eq!(phone.await.unwrap(), 200);
}

#[tokio::test]
async fn announced_bodies_that_do_not_come_leave_room_for_the_others() {
    let addr = start().await;
    let (socket, _) = hello(addr, ID, SECRET).await;
    echo(socket);
    let mut silent = Vec::new();
    for _ in 0..8 {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let head =
            format!("POST /d/{ID} HTTP/1.1\r\nHost: x\r\nContent-Length: {MAX_PACKET}\r\n\r\n");
        s.write_all(head.as_bytes()).await.unwrap();
        silent.push(s);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let large = "a".repeat(3_000_000);
    assert_eq!(post(addr, &format!("/d/{ID}"), &large).await.0, 200);
}

/// A phone that hangs up takes its packet out of the queue: neither kept, nor sent.
#[tokio::test]
#[cfg_attr(
    windows,
    ignore = "Windows takes a write of any size at once: nothing ever waits"
)]
async fn calls_given_up_in_the_queue_are_not_sent() {
    let addr = start().await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    let path = format!("/d/{ID}");
    // More than the system takes at once: written while the PC does not read.
    let first = start_post(addr, "", &path, &"a".repeat(5_000_000)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    for _ in 0..20 {
        // Each one fits alone with the first, not two: those before have given their memory back.
        let cut = start_post(addr, "", &path, &"b".repeat(700_000)).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        drop(cut);
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let last = start_post(addr, "", &path, "last").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    for expected in ["a", "last"] {
        let ToDevice::Request { body, .. } = receive(&mut socket).await else {
            panic!("no request");
        };
        assert!(body.starts_with(expected), "got {:?}", body.get(..4));
    }
    drop((first, last));
}

#[tokio::test]
#[cfg_attr(
    windows,
    ignore = "Windows takes a write of any size at once: nothing ever waits"
)]
async fn answers_that_are_not_read_are_bounded_and_given_up() {
    let addr = start_with(|cfg| {
        cfg.trust_proxy = true;
        cfg.write_stall = Duration::from_millis(1500);
    })
    .await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    let path = format!("/d/{ID}");
    // Each answer is close to the limit of a message (4 MiB); an address has 6 MiB for them.
    tokio::spawn(async move {
        loop {
            let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
                break;
            };
            answer(&mut socket, rid, &"a".repeat(4_000_000)).await;
        }
    });
    let _unread = start_post(addr, "192.0.2.1", &path, "x").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(post_from(addr, "192.0.2.1", &path, "x").await.0, 503);
    assert_eq!(post_from(addr, "192.0.2.2", &path, "x").await.0, 200);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(post_from(addr, "192.0.2.1", &path, "x").await.0, 200);
}

#[tokio::test]
async fn silent_pcs_of_one_address_do_not_stop_the_others() {
    let addr = start_with(|cfg| {
        cfg.trust_proxy = true;
        cfg.max_devices_per_address = 6;
    })
    .await;
    let mut silent = Vec::new();
    for i in 1..=6 {
        let id = format!("{i:032x}");
        let (mut socket, _) = hello_from(addr, "192.0.2.1", &id, SECRET).await;
        let phone = start_post(addr, "192.0.2.1", &format!("/d/{id}"), "x").await;
        receive(&mut socket).await;
        silent.push((socket, phone));
    }
    let (socket, _) = hello_from(addr, "192.0.2.2", ID, SECRET).await;
    echo(socket);
    let call = post_from(
        addr,
        "192.0.2.3",
        "/d/0123456789abcdef0123456789abcdef",
        "abc",
    );
    let answer = tokio::time::timeout(Duration::from_secs(3), call).await;
    assert_eq!(answer.expect("left waiting"), (200, "cba".into()));
}

#[tokio::test]
async fn answers_carry_the_security_headers_and_a_final_status() {
    let addr = start().await;
    let (mut socket, _) = hello(addr, ID, SECRET).await;
    for (status, expected) in [(200, "200"), (103, "502")] {
        let mut phone = start_post(addr, "", &format!("/d/{ID}"), "x").await;
        let ToDevice::Request { rid, .. } = receive(&mut socket).await else {
            panic!("no request");
        };
        let body = "ok".to_owned();
        let reply = FromDevice::Response { rid, status, body };
        let text = serde_json::to_string(&reply).unwrap();
        socket.send(Message::Text(text.into())).await.unwrap();
        let mut out = String::new();
        phone.read_to_string(&mut out).await.unwrap();
        assert_eq!(&out[9..12], expected);
        assert!(out.contains("x-content-type-options: nosniff"), "{out}");
        assert!(out.contains("referrer-policy: no-referrer"), "{out}");
    }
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
    // Nor is its packet read.
    let unread = head_only(addr, &format!("/d/{}", id(2)), MAX_PACKET).await;
    assert_eq!(unread, 404);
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
