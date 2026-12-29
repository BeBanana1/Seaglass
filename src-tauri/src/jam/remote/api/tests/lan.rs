//! Sealed calls from the linked phone on the local network (#220), served for real.

use super::handoff::{sample, start_with};
use super::*;
use crate::handoff::sealed::{self, LanKey};

/// Raw `POST /api/sealed` with `X-Jam-Lan: key_id` (none if empty).
async fn post_sealed(addr: SocketAddr, key_id: &str, packet: &[u8]) -> (u16, Vec<u8>) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let id = if key_id.is_empty() {
        String::new()
    } else {
        format!("X-Jam-Lan: {key_id}\r\n")
    };
    let head = format!(
        "POST /api/sealed HTTP/1.1\r\nHost: 127.0.0.1\r\n{id}Content-Length: {}\r\n\r\n",
        packet.len()
    );
    s.write_all(head.as_bytes()).await.unwrap();
    s.write_all(packet).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let end = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let status = std::str::from_utf8(&out[9..12]).unwrap().parse().unwrap();
    (status, out[end..].to_vec())
}

fn request(path: &str, at: i64) -> sealed::Request {
    sealed::Request {
        at,
        path: path.into(),
        code: CODE.into(),
        body: String::new(),
    }
}

#[tokio::test]
async fn the_pc_says_it_takes_sealed_calls() {
    // Even with handoffs only, where nothing of the remote page is served.
    let (addr, _site) = start_with(false, true).await;
    let (status, body) = call(addr, "GET", "/api/sealed", "", "").await;
    assert_eq!((status, body.as_str()), (200, sealed::LAN_PROTOCOL));
}

#[tokio::test]
async fn a_sealed_call_is_served_and_cannot_be_replayed() {
    let (addr, site) = start_with(true, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let now = crate::jam::clock::now_ms();
    let (packet, nonce) = sealed::seal_lan_request(&key, &request("/api/next", now));
    let (status, body) = post_sealed(addr, key.id(), &packet).await;
    assert_eq!(status, 200);
    let answer = sealed::open_lan_response(&key, &nonce, &body).unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(last(&site.remote), Some(Command::Next));

    let (status, body) = post_sealed(addr, key.id(), &packet).await;
    assert_eq!(status, 409);
    assert!(String::from_utf8_lossy(&body).contains("replay"));
    assert_eq!(site.remote.commands.lock().unwrap().len(), 1);

    // The code inside is still checked.
    let mut wrong = request("/api/next", now);
    wrong.code = "ZZ23CDEF45GH".into();
    let (packet, nonce) = sealed::seal_lan_request(&key, &wrong);
    let (_, body) = post_sealed(addr, key.id(), &packet).await;
    assert_eq!(
        sealed::open_lan_response(&key, &nonce, &body)
            .unwrap()
            .status,
        401
    );
}

#[tokio::test]
async fn a_request_out_of_time_gets_the_pc_clock() {
    let (addr, _site) = start_with(true, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let now = crate::jam::clock::now_ms();
    let (packet, nonce) = sealed::seal_lan_request(&key, &request("/api/join", now - 3_600_000));
    let (status, body) = post_sealed(addr, key.id(), &packet).await;
    // Sealed for this request (#270): nobody else can send the phone a clock.
    assert_eq!(status, 200);
    let answer = sealed::open_lan_response(&key, &nonce, &body).unwrap();
    assert_eq!(answer.status, 409);
    let refusal: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(refusal["error"], "clock");
    assert!(refusal["now"].as_i64().unwrap() >= now);
}

/// Someone on the network sends again what they read (#457): the PC's time once at most, then a
/// failed attempt each time.
#[tokio::test]
async fn replayed_calls_end_up_blocked() {
    let (addr, _site) = start_with(true, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let now = crate::jam::clock::now_ms();
    let (packet, _) = sealed::seal_lan_request(&key, &request("/api/join", now - 3_600_000));
    assert_eq!(post_sealed(addr, key.id(), &packet).await.0, 200);
    for _ in 0..MAX_FAILURES {
        assert_eq!(post_sealed(addr, key.id(), &packet).await.0, 409);
    }
    assert_eq!(post_sealed(addr, key.id(), &packet).await.0, 429);
}

#[tokio::test]
async fn a_wrong_key_counts_as_a_wrong_code() {
    let (addr, _site) = start_with(true, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let other = LanKey::derive("ZZ23CDEF45GH").unwrap();
    let now = crate::jam::clock::now_ms();
    let (packet, _) = sealed::seal_lan_request(&other, &request("/api/join", now));
    assert_eq!(post_sealed(addr, "", &packet).await.0, 401);
    // The right id with a packet sealed under another key: damaged or forged, and counted
    // as a failure too (#270).
    assert_eq!(post_sealed(addr, key.id(), &packet).await.0, 400);
    for _ in 2..MAX_FAILURES {
        assert_eq!(post_sealed(addr, other.id(), &packet).await.0, 401);
    }
    assert_eq!(post_sealed(addr, other.id(), &packet).await.0, 429);
    // The address is blocked for the plain calls too.
    assert_eq!(post(addr, "/api/join", "").await.0, 429);
}

#[tokio::test]
async fn a_large_sealed_body_is_only_read_for_the_right_key() {
    let (addr, site) = start_with(false, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let mut give = request("/api/handoff/give", crate::jam::clock::now_ms());
    give.body = serde_json::to_string(&sample(3_000)).unwrap();
    let (packet, nonce) = sealed::seal_lan_request(&key, &give);
    assert!(packet.len() > 2 * 1024);
    let (status, body) = post_sealed(addr, key.id(), &packet).await;
    assert_eq!(status, 200);
    assert_eq!(
        sealed::open_lan_response(&key, &nonce, &body)
            .unwrap()
            .status,
        200
    );
    assert_eq!(site.remote.given.lock().unwrap().len(), 1);
    // Wrong id: the connection is closed before the body is read.
    let mut s = TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST /api/sealed HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Jam-Lan: {}\r\nContent-Length: {}\r\n\r\n",
        LanKey::derive("ZZ23CDEF45GH").unwrap().id(),
        packet.len()
    );
    s.write_all(head.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out).await;
    assert!(out.is_empty());
}

/// At most 2 large bodies are read at a time (#270): a third is closed before its body is
/// read, and a freed slot is taken again.
#[tokio::test]
async fn only_two_large_bodies_are_read_at_a_time() {
    let (addr, site) = start_with(false, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let head = format!(
        "POST /api/sealed HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Jam-Lan: {}\r\nContent-Length: 100000\r\n\r\n",
        key.id()
    );
    // Two heads whose bodies never come: they hold both slots.
    let mut held = Vec::new();
    for _ in 0..2 {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(head.as_bytes()).await.unwrap();
        held.push(s);
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    tokio::time::timeout(std::time::Duration::from_secs(3), s.read_to_end(&mut out))
        .await
        .expect("a third large body was waited for")
        .unwrap();
    assert!(out.is_empty());
    // The held connections end: their slots are free again.
    drop(held);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let mut give = request("/api/handoff/give", crate::jam::clock::now_ms());
    give.body = serde_json::to_string(&sample(3_000)).unwrap();
    let (packet, _) = sealed::seal_lan_request(&key, &give);
    assert_eq!(post_sealed(addr, key.id(), &packet).await.0, 200);
    assert_eq!(site.remote.given.lock().unwrap().len(), 1);
}

/// Repeatedly stalling/aborting large bodies with a valid cleartext key id counts as failed
/// attempts and blocks the sender (#270).
#[tokio::test]
async fn aborted_large_bodies_count_as_failures() {
    let (addr, _) = start_with(false, true).await;
    let key = LanKey::derive(CODE).unwrap();
    let head = format!(
        "POST /api/sealed HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Jam-Lan: {}\r\nContent-Length: 100000\r\n\r\n",
        key.id()
    );
    for _ in 0..crate::jam::guard::MAX_FAILURES {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(head.as_bytes()).await.unwrap();
        drop(s);
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let (status, _) = post_sealed(addr, key.id(), b"bad").await;
    assert_eq!(status, 429);
}

/// The phone's client: sealed calls, clock offset, state stream token.
#[tokio::test]
async fn the_phone_seals_its_calls_and_follows_the_pc_clock() {
    let (addr, site) = start_with(true, true).await;
    let link = crate::handoff::Link::parse(&format!("http://{addr}/#{CODE}")).unwrap();
    link.check().await.unwrap();
    assert_eq!(link.sealed_with(), Some(true));

    // Phone an hour behind: refused once, then followed.
    link.skew_clock(-3_600_000);
    link.check().await.unwrap();
    let (path, body) = crate::handoff::remote::RemoteAction::Next
        .to_request()
        .unwrap();
    link.post_remote_lan(path, body).await.unwrap();
    assert_eq!(last(&site.remote), Some(Command::Next));

    // The stream opens with a single-use token, never with the code.
    let url = link.events_url().await.unwrap();
    assert!(url.contains("token=") && !url.contains(CODE), "{url}");
    let client = crate::handoff::Link::lan_stream_client().unwrap();
    let stream = client.get(&url).send().await.unwrap();
    assert_eq!(stream.status(), 200);
    drop(stream);
    assert_eq!(client.get(&url).send().await.unwrap().status(), 401);
}

/// A PC from before #220 (or someone on the network answering for it): 404 to everything
/// but `POST /api/join` with the code in clear. Returns the request lines it saw.
pub(super) async fn older_pc() -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let (listener, addr) = listen().await;
    (addr, someone_on(listener, "404 Not Found"))
}

/// Same, on `listener`, with `unknown` as the answer to everything else.
pub(super) fn someone_on(listener: TcpListener, unknown: &'static str) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let mut buf = vec![0; 4096];
            let n = s.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let line = head.lines().next().unwrap_or("").to_owned();
            let coded = head
                .to_ascii_lowercase()
                .contains("x-jam-code: ab23cdef45gh");
            let status = match line.split(' ').nth(1) {
                Some("/api/join") if coded => "200 OK",
                Some("/api/join") => "401 Unauthorized",
                _ => unknown,
            };
            log.lock().unwrap().push(line);
            let response =
                format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(response.as_bytes()).await;
        }
    });
    seen
}

/// A PC from before #220: the phone keeps plain HTTP, and never wastes an attempt on
/// `POST /api/sealed`.
#[tokio::test]
async fn an_older_pc_is_reached_in_plain_http() {
    let (addr, seen) = older_pc().await;
    let link = crate::handoff::Link::parse(&format!("http://{addr}/#{CODE}")).unwrap();
    link.check().await.unwrap();
    assert_eq!(link.sealed_with(), Some(false));
    assert_eq!(link.pin_to_keep(), None, "nothing to pin");
    let url = link.events_url().await.unwrap();
    assert!(url.contains("code="), "{url}");
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        ["GET /api/sealed HTTP/1.1", "POST /api/join HTTP/1.1"],
        "no sealed POST to an older PC"
    );
}

/// A link pinned to sealed calls (#226) whose PC now answers 404 to the probe: refused with
/// a message, and the code never goes out in plain HTTP.
#[tokio::test]
async fn a_pinned_link_is_never_downgraded_to_plain_http() {
    let (addr, seen) = older_pc().await;
    let link = crate::handoff::Link::parse(&format!("http://{addr}/#{CODE}"))
        .unwrap()
        .relinking(Some(&format!("http://{addr}/")));
    let refusal = crate::handoff::Link::not_sealed_message();
    assert_eq!(link.check().await.unwrap_err(), refusal);
    // Not kept as "plain": asked again at the next call, in case the PC is back.
    assert_eq!(link.sealed_with(), None);
    let (path, body) = crate::handoff::remote::RemoteAction::Next
        .to_request()
        .unwrap();
    assert_eq!(
        link.post_remote_lan(path, body).await,
        Err(crate::handoff::RemoteError::Other(refusal.clone()))
    );
    assert_eq!(
        link.events_url().await,
        Err(crate::handoff::RemoteError::Other(refusal.clone()))
    );
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|l| l == "GET /api/sealed HTTP/1.1"),
        "only the probe, never a call with the code"
    );

    // Plain HTTP learned meanwhile by a link made without the pin (after "Unlink" on
    // another screen, say): the pinned link still refuses, without even asking.
    let relinked = crate::handoff::Link::parse(&format!("http://{addr}/#{CODE}")).unwrap();
    relinked.check_new().await.unwrap();
    assert_eq!(relinked.sealed_with(), Some(false));
    let before = seen.lock().unwrap().len();
    assert_eq!(link.check().await.unwrap_err(), refusal);
    assert_eq!(seen.lock().unwrap().len(), before);
}

/// A pinned link still works with a PC that takes sealed calls, and a link checked against
/// one is pinned when saved.
#[tokio::test]
async fn a_sealed_answer_is_pinned() {
    let (addr, _site) = start_with(true, true).await;
    let link = crate::handoff::Link::parse(&format!("http://{addr}/#{CODE}")).unwrap();
    assert_eq!(link.pin_to_keep(), None);
    link.check_new().await.unwrap();
    assert_eq!(link.pin_to_keep(), Some(format!("http://{addr}/")));
    let pinned = link.relinking(Some(&format!("http://{addr}/")));
    pinned.check().await.unwrap();
    assert_eq!(pinned.sealed_with(), Some(true));
}

/// Linking the pinned PC again (#226), which is what a user does after a refusal: a 404
/// meanwhile is still refused, the code never goes out and the pin is kept. Another PC's
/// pin does not hold this address.
#[tokio::test]
async fn linking_the_pinned_pc_again_keeps_the_pin() {
    let (addr, seen) = older_pc().await;
    let base = format!("http://{addr}/");
    let relinked = crate::handoff::Link::parse(&format!("{base}#{CODE}"))
        .unwrap()
        .relinking(Some(&base));
    assert_eq!(
        relinked.check_new().await.unwrap_err(),
        crate::handoff::Link::not_sealed_message()
    );
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|l| l == "GET /api/sealed HTTP/1.1"),
        "only the probe, never a call with the code"
    );
    assert_eq!(relinked.pin_to_keep(), Some(base.clone()));

    let other = crate::handoff::Link::parse(&format!("{base}#{CODE}"))
        .unwrap()
        .relinking(Some("http://192.168.1.20:47801/"));
    other.check_new().await.unwrap();
    assert_eq!(other.pin_to_keep(), None);
}
