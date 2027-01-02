//! Relay end to end: a fake host over WebSocket, guests over HTTP.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use seaglass_relay::protocol::{FromHost, Resume, ToHost};
use seaglass_relay::{Config, listen, serve};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const KEY: &str = "cle-de-test";
const CODE: &str = "AB23CD";

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start(config: impl FnOnce(&mut Config)) -> SocketAddr {
    let listener = listen("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config::new("https://jam.example/", KEY);
    config(&mut cfg);
    tokio::spawn(serve(listener, cfg));
    addr
}

async fn connect_host(addr: SocketAddr, key: &str) -> Result<Socket, String> {
    connect_host_from(addr, key, "127.0.0.1").await
}

/// `ip` only counts with `trust_proxy`.
async fn connect_host_from(addr: SocketAddr, key: &str, ip: &str) -> Result<Socket, String> {
    let mut request = format!("ws://{addr}/host").into_client_request().unwrap();
    let headers = request.headers_mut();
    headers.insert("authorization", format!("Bearer {key}").parse().unwrap());
    headers.insert("x-forwarded-for", ip.parse().unwrap());
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(socket, _)| socket)
        .map_err(|e| e.to_string())
}

async fn send(socket: &mut Socket, message: &FromHost) {
    let text = serde_json::to_string(message).unwrap();
    socket.send(Message::Text(text.into())).await.unwrap();
}

async fn receive(socket: &mut Socket) -> ToHost {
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

/// Connected host: returns the connection, the identifier and the secret of the Jam.
async fn host(addr: SocketAddr, resume: Option<Resume>) -> (Socket, String, String, bool) {
    let mut socket = connect_host(addr, KEY).await.unwrap();
    send(
        &mut socket,
        &FromHost::Hello {
            code: CODE.into(),
            resume,
        },
    )
    .await;
    match receive(&mut socket).await {
        ToHost::Ready {
            id,
            secret,
            url,
            resumed,
        } => {
            assert_eq!(url, format!("https://jam.example/j/{id}/"));
            (socket, id, secret, resumed)
        }
        other => panic!("expected ready, got {other:?}"),
    }
}

/// Answers each request with the path, the client and the code received.
fn echo(mut socket: Socket) -> tokio::task::JoinHandle<Socket> {
    tokio::spawn(async move {
        while let Some(Ok(message)) = socket.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let Ok(ToHost::Request {
                rid,
                client,
                path,
                code,
                body,
            }) = serde_json::from_str(&text)
            else {
                break;
            };
            let echoed =
                serde_json::json!({ "path": path, "client": client, "code": code, "body": body });
            let reply = FromHost::Response {
                rid,
                status: 200,
                body: echoed.to_string(),
            };
            let text = serde_json::to_string(&reply).unwrap();
            if socket.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
        socket
    })
}

async fn http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    code: &str,
    body: &str,
) -> (u16, String, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nX-Jam-Code: {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (
        head[9..12].parse().unwrap(),
        head.to_owned(),
        body.to_owned(),
    )
}

#[tokio::test]
async fn health_and_version_are_public() {
    let addr = start(|_| {}).await;
    let (status, _, body) = http(addr, "GET", "/healthz", "", "").await;
    assert_eq!((status, body.as_str()), (200, "ok"));
    let (status, _, body) = http(addr, "GET", "/version", "", "").await;
    assert_eq!(status, 200);
    assert_eq!(body, seaglass_relay::version());
    assert!(body.starts_with(&format!("seaglass-relay {} ", env!("CARGO_PKG_VERSION"))));
}

#[tokio::test]
async fn hosts_need_the_build_key() {
    let addr = start(|_| {}).await;
    let refused = connect_host(addr, "mauvaise").await.unwrap_err();
    assert!(refused.contains("401"), "{refused}");
}

#[tokio::test]
async fn guests_reach_the_host_through_the_relay() {
    let addr = start(|_| {}).await;
    let (socket, id, _, resumed) = host(addr, None).await;
    assert!(!resumed);
    let _host = echo(socket);

    let (status, head, page) = http(addr, "GET", &format!("/j/{id}/"), "", "").await;
    assert_eq!(status, 200);
    assert!(page.contains("jam.js"));
    assert!(
        head.to_ascii_lowercase()
            .contains("content-security-policy")
    );
    assert_eq!(http(addr, "GET", &format!("/j/{id}"), "", "").await.0, 308);
    assert_eq!(http(addr, "GET", "/j/inconnue/", "", "").await.0, 404);

    let path = format!("/j/{id}/api/search");
    let (status, _, body) = http(addr, "POST", &path, CODE, r#"{"query":"x"}"#).await;
    assert_eq!(status, 200);
    let echoed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(echoed["path"], "/api/search");
    assert_eq!(echoed["client"], "127.0.0.1");
    assert_eq!(echoed["code"], CODE);
    assert_eq!(echoed["body"], r#"{"query":"x"}"#);
}

#[tokio::test]
async fn state_is_pushed_to_open_pages() {
    let addr = start(|_| {}).await;
    let (mut socket, id, _, _) = host(addr, None).await;

    let wrong = format!("/j/{id}/api/events?code=ZZZZZZ");
    assert_eq!(http(addr, "GET", &wrong, "", "").await.0, 401);

    let mut s = TcpStream::connect(addr).await.unwrap();
    let request = format!("GET /j/{id}/api/events?code=ab2-3cd HTTP/1.1\r\nHost: x\r\n\r\n");
    s.write_all(request.as_bytes()).await.unwrap();
    let mut lines = BufReader::new(s).lines();
    // Lets the stream open before the host publishes.
    tokio::time::sleep(Duration::from_millis(200)).await;
    send(
        &mut socket,
        &FromHost::State {
            data: r#"{"now":null,"paused":true,"queue":[]}"#.into(),
        },
    )
    .await;
    let data = loop {
        let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
            .await
            .expect("no state received")
            .unwrap()
            .unwrap();
        if let Some(data) = line.strip_prefix("data: ") {
            break data.to_owned();
        }
    };
    assert_eq!(data, r#"{"now":null,"paused":true,"queue":[]}"#);
}

#[tokio::test]
async fn a_disconnected_host_can_resume_the_same_jam() {
    let addr = start(|_| {}).await;
    let (socket, id, secret, _) = host(addr, None).await;
    drop(socket);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let path = format!("/j/{id}/api/join");
    let (status, _, body) = http(addr, "POST", &path, CODE, "").await;
    assert_eq!((status, body.as_str()), (503, r#"{"error":"offline"}"#));
    // The page stays served during the resume delay.
    assert_eq!(http(addr, "GET", &format!("/j/{id}/"), "", "").await.0, 200);

    // Wrong secret: new Jam, no resume.
    let wrong = Resume {
        id: id.clone(),
        secret: "faux".into(),
    };
    let (other, other_id, _, resumed) = host(addr, Some(wrong)).await;
    assert!(!resumed);
    assert_ne!(other_id, id);
    drop(other);

    let (socket, again, _, resumed) = host(
        addr,
        Some(Resume {
            id: id.clone(),
            secret,
        }),
    )
    .await;
    assert!(resumed);
    assert_eq!(again, id);
    let _host = echo(socket);
    assert_eq!(http(addr, "POST", &path, CODE, "").await.0, 200);
}

/// The host stops the Jam (#410): unlike a cut, nothing waits for it.
#[tokio::test]
async fn a_jam_ended_by_its_host_is_over_at_once() {
    let addr = start(|c| c.max_jams_per_address = 1).await;
    let (mut socket, id, secret, _) = host(addr, None).await;
    let mut page = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "GET /j/{id}/api/events?code={CODE} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    );
    page.write_all(request.as_bytes()).await.unwrap();
    // The answer starts: the page is open.
    let mut first = [0; 12];
    page.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"HTTP/1.1 200");

    send(&mut socket, &FromHost::Close).await;
    let mut rest = String::new();
    tokio::time::timeout(Duration::from_secs(5), page.read_to_string(&mut rest))
        .await
        .expect("the state stream goes on")
        .unwrap();
    // The page then asks for the Jam again, and shows that it has ended.
    let path = format!("/j/{id}/api/join");
    let (status, _, body) = http(addr, "POST", &path, CODE, "").await;
    assert_eq!((status, body.as_str()), (404, r#"{"error":"ended"}"#));
    assert_eq!(http(addr, "GET", &format!("/j/{id}/"), "", "").await.0, 404);

    // The only slot of the address is free, and the Jam cannot be resumed.
    let (_host, other, _, resumed) = host(
        addr,
        Some(Resume {
            id: id.clone(),
            secret,
        }),
    )
    .await;
    assert!(!resumed);
    assert_ne!(other, id);
}

/// Network change (gitea#253): the host comes back while the relay still thinks the
/// old connection is open. Same Jam, and guests reach the new connection.
#[tokio::test]
async fn a_host_resumes_while_its_old_connection_is_still_open() {
    let addr = start(|_| {}).await;
    let (old, id, secret, _) = host(addr, None).await;
    let resume = Resume {
        id: id.clone(),
        secret,
    };
    let (socket, again, _, resumed) = host(addr, Some(resume)).await;
    assert!(resumed);
    assert_eq!(again, id);

    let _host = echo(socket);
    let path = format!("/j/{id}/api/join");
    assert_eq!(http(addr, "POST", &path, CODE, "").await.0, 200);
    // The old connection, closed afterwards, does not cut the new one.
    drop(old);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(http(addr, "POST", &path, CODE, "").await.0, 200);
}

#[tokio::test]
async fn one_address_cannot_fill_the_relay() {
    let addr = start(|c| c.max_jams_per_address = 2).await;
    let (_first, _, _, _) = host(addr, None).await;
    let (_second, _, _, _) = host(addr, None).await;
    let mut third = connect_host(addr, KEY).await.unwrap();
    send(
        &mut third,
        &FromHost::Hello {
            code: CODE.into(),
            resume: None,
        },
    )
    .await;
    assert_eq!(
        receive(&mut third).await,
        ToHost::Error {
            message: "too many Jams open from this address".into()
        }
    );
}

#[tokio::test]
async fn the_relay_refuses_jams_beyond_its_limits() {
    let addr = start(|c| {
        c.max_jams = 1;
        c.creations_per_hour = 2;
    })
    .await;
    let (_first, _, _, _) = host(addr, None).await;
    let mut second = connect_host(addr, KEY).await.unwrap();
    send(
        &mut second,
        &FromHost::Hello {
            code: CODE.into(),
            resume: None,
        },
    )
    .await;
    assert_eq!(
        receive(&mut second).await,
        ToHost::Error {
            message: "relay full".into()
        }
    );
}

#[tokio::test]
async fn guests_are_rate_limited() {
    let addr = start(|c| c.requests_per_minute = 2).await;
    let (socket, id, _, _) = host(addr, None).await;
    let _host = echo(socket);
    let path = format!("/j/{id}/api/join");
    assert_eq!(http(addr, "POST", &path, CODE, "").await.0, 200);
    assert_eq!(http(addr, "POST", &path, CODE, "").await.0, 200);
    assert_eq!(http(addr, "POST", &path, CODE, "").await.0, 429);
    // SSE stream shares the per-address request rate limit too.
    assert_eq!(
        http(
            addr,
            "GET",
            &format!("/j/{id}/api/events?code={CODE}"),
            "",
            ""
        )
        .await
        .0,
        429
    );
}

/// First answer to a host at `ip` saying `hello` with `code` and `resume`.
async fn hello_from(
    addr: SocketAddr,
    ip: &str,
    code: &str,
    resume: Option<Resume>,
) -> (Socket, ToHost) {
    let mut socket = connect_host_from(addr, KEY, ip).await.unwrap();
    let hello = FromHost::Hello {
        code: code.into(),
        resume,
    };
    send(&mut socket, &hello).await;
    let answer = receive(&mut socket).await;
    (socket, answer)
}

#[tokio::test]
async fn resuming_from_elsewhere_does_not_escape_the_address_limit() {
    let addr = start(|cfg| {
        cfg.trust_proxy = true;
        cfg.max_jams_per_address = 1;
    })
    .await;
    let mut open = Vec::new();
    for (i, allowed) in [true, false].into_iter().enumerate() {
        let (socket, ready) = hello_from(addr, "192.0.2.1", CODE, None).await;
        let ToHost::Ready { id, secret, .. } = ready else {
            panic!("Jam {i}: {ready:?}");
        };
        open.push(socket);
        let resume = Resume { id, secret };
        let (socket, moved) = hello_from(addr, "192.0.2.2", CODE, Some(resume.clone())).await;
        open.push(socket);
        if allowed {
            assert!(matches!(moved, ToHost::Ready { resumed: true, .. }));
            continue;
        }
        assert_eq!(
            moved,
            ToHost::Error {
                message: "too many Jams open from this address".into()
            }
        );
        // The Jam is still there for its own address.
        let (_socket, back) = hello_from(addr, "192.0.2.1", CODE, Some(resume)).await;
        assert!(matches!(back, ToHost::Ready { resumed: true, .. }));
    }
}

#[tokio::test]
async fn an_invalid_code_opens_no_jam() {
    let addr = start(|cfg| cfg.max_jams = 1).await;
    for code in ["", "AB 23", &"A".repeat(10_000)] {
        let (_socket, answer) = hello_from(addr, "192.0.2.1", code, None).await;
        assert_eq!(
            answer,
            ToHost::Error {
                message: "invalid code".into()
            }
        );
    }
    let (_socket, ready) = hello_from(addr, "192.0.2.1", CODE, None).await;
    assert!(matches!(ready, ToHost::Ready { .. }));
}

/// Raw request with `extra` header lines: status, or `None` if the relay hung up without one.
async fn status_of(addr: SocketAddr, target: &str, extra: &str) -> Option<u16> {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST {target} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{extra}Content-Length: 2\r\n\r\n{{}}"
    );
    s.write_all(head.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    // A connection closed with unread bytes may end with a reset, after the answer.
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out)).await;
    String::from_utf8_lossy(&out).get(9..12)?.parse().ok()
}

#[tokio::test]
async fn a_guest_cannot_send_the_host_a_message_it_refuses() {
    let addr = start(|_| {}).await;
    let (mut socket, id, _, _) = host(addr, None).await;
    let api = format!("/j/{id}/api/state");
    // The host refuses a message over 256 KiB by closing the connection: none of these may
    // reach it, whatever the relay answers.
    let long = |n: usize| format!("X-Jam-Code: {}\r\n", "A".repeat(n));
    assert_eq!(status_of(addr, &api, &long(300_000)).await, Some(431));
    assert_eq!(status_of(addr, &api, &long(1_000)).await, Some(401));
    let call = format!("/j/{id}/api/{}", "a".repeat(10_000));
    assert_eq!(status_of(addr, &call, "").await, Some(404));
    let many: String = (0..20)
        .map(|i| format!("X-{i}: {}\r\n", "a".repeat(1_000)))
        .collect();
    assert_eq!(status_of(addr, &api, &many).await, Some(431));

    // Room for the cookies of a parent domain: under the limit, so the route itself answers.
    let cookies = format!("Cookie: {}\r\n", "a".repeat(10_000));
    assert_eq!(status_of(addr, "/healthz", &cookies).await, Some(405));

    // The first request the host gets is the valid one.
    let guest = tokio::spawn(async move { http(addr, "POST", &api, CODE, "{}").await.0 });
    let ToHost::Request { rid, code, .. } = receive(&mut socket).await else {
        panic!("expected a request");
    };
    assert_eq!(code.as_deref(), Some(CODE));
    let body = "{}".to_owned();
    let answer = FromHost::Response {
        rid,
        status: 200,
        body,
    };
    send(&mut socket, &answer).await;
    assert_eq!(guest.await.unwrap(), 200);
}

#[tokio::test]
async fn a_request_with_a_huge_head_is_refused_and_its_connection_closed() {
    let addr = start(|_| {}).await;
    // Without `Connection: close` from the client: the relay hangs up by itself.
    let answer = |head: String| async move {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(head.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        let closed = tokio::time::timeout(Duration::from_secs(1), s.read_to_end(&mut out)).await;
        let status = String::from_utf8_lossy(&out).get(9..12).map(str::to_owned);
        (status.unwrap_or_default(), closed.is_ok())
    };
    let big = "a".repeat(20_000);
    let refused = ("431".to_owned(), true);
    let header = format!("GET /healthz HTTP/1.1\r\nHost: x\r\nX-Pad: {big}\r\n\r\n");
    assert_eq!(answer(header).await, refused, "header");
    let query = format!("GET /healthz?{big} HTTP/1.1\r\nHost: x\r\n\r\n");
    assert_eq!(answer(query).await, refused, "query");
    // Absolute form: the host is in the address, neither in the path nor in the headers.
    let host = format!("GET http://{big}/healthz HTTP/1.1\r\nHost: x\r\n\r\n");
    assert_eq!(answer(host).await, refused, "absolute form");
    // An ordinary request keeps its connection.
    let small = "GET /healthz HTTP/1.1\r\nHost: x\r\n\r\n".to_owned();
    assert_eq!(answer(small).await, ("200".to_owned(), false));
}

/// First bytes of a state stream opened from `ip`, whose client then reads nothing more.
async fn open_page(addr: SocketAddr, id: &str, ip: &str) -> (TcpStream, String) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(8 * 1024).unwrap();
    let mut s = socket.connect(addr).await.unwrap();
    let request = format!(
        "GET /j/{id}/api/events?code={CODE} HTTP/1.1\r\nHost: x\r\nX-Forwarded-For: {ip}\r\n\r\n"
    );
    s.write_all(request.as_bytes()).await.unwrap();
    let mut status = [0; 12];
    s.read_exact(&mut status).await.unwrap();
    (s, String::from_utf8_lossy(&status[9..]).into_owned())
}

#[tokio::test]
async fn one_address_cannot_take_all_the_pages_of_a_jam() {
    let addr = start(|cfg| {
        cfg.trust_proxy = true;
        cfg.max_streams = 3;
        cfg.max_streams_per_address = 2;
    })
    .await;
    let (_socket, id, _, _) = host(addr, None).await;
    let mut pages = Vec::new();
    for (ip, expected) in [
        ("192.0.2.1", "200"),
        ("192.0.2.1", "200"),
        ("192.0.2.1", "429"),
        ("192.0.2.2", "200"),
        // The Jam's own limit.
        ("192.0.2.3", "429"),
    ] {
        let (page, status) = open_page(addr, &id, ip).await;
        assert_eq!(status, expected, "{ip}");
        pages.push(page);
    }
}

#[tokio::test]
async fn a_page_that_does_not_read_is_cut() {
    let addr = start(|cfg| {
        cfg.max_streams = 1;
        cfg.write_stall = Duration::from_millis(300);
    })
    .await;
    let (mut socket, id, _, _) = host(addr, None).await;
    let (_stuck, status) = open_page(addr, &id, "").await;
    assert_eq!(status, "200");
    assert_eq!(open_page(addr, &id, "").await.1, "429");
    // States until the system's buffers are full: then the relay waits, and gives up.
    let filling = async {
        for i in 0..100_000 {
            let data = format!("{i}{}", "a".repeat(60_000));
            send(&mut socket, &FromHost::State { data }).await;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let freed = async {
        while open_page(addr, &id, "").await.1 != "200" {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    tokio::select! {
        () = filling => {}
        freed = tokio::time::timeout(Duration::from_secs(20), freed) => {
            assert!(freed.is_ok(), "the stuck page kept its slot");
        }
    }
}

#[tokio::test]
async fn a_host_cannot_answer_with_any_status() {
    let addr = start(|_| {}).await;
    let (mut socket, id, _, _) = host(addr, None).await;
    for (status, expected) in [(101, 502), (700, 502), (409, 409)] {
        let path = format!("/j/{id}/api/join");
        let guest = tokio::spawn(async move { http(addr, "POST", &path, CODE, "{}").await.0 });
        let ToHost::Request { rid, .. } = receive(&mut socket).await else {
            panic!("expected a request");
        };
        let body = "{}".to_owned();
        send(&mut socket, &FromHost::Response { rid, status, body }).await;
        assert_eq!(guest.await.unwrap(), expected, "{status}");
    }
}
