//! A phone whose PC changed address (#388): both sides for real, on the loopback. The PC's old
//! address is a port where nobody, or somebody else, answers.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::net::{TcpSocket, UdpSocket};

use super::handoff::start_with;
use super::*;
use crate::handoff::sealed::{self, Found, LanKey};
use crate::handoff::{Link, RemoteError};
use crate::jam::remote::finder;

/// The finder of a PC whose remote control is served on `port`.
async fn finder_of(owner: &Arc<Owner>, port: u16) -> SocketAddrV4 {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let SocketAddr::V4(addr) = socket.local_addr().unwrap() else {
        panic!("IPv4 only");
    };
    let owner = Arc::clone(owner);
    tokio::spawn(async move { finder::serve(&socket, &owner, port).await });
    addr
}

/// An address of the PC where nobody listens anymore, reserved as long as its socket lives: another
/// test given the same port would answer there (#452).
fn left_address() -> (SocketAddr, TcpSocket) {
    let reserved = TcpSocket::new_v4().unwrap();
    reserved.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = reserved.local_addr().unwrap();
    Link::new_address(addr);
    (addr, reserved)
}

fn link(addr: SocketAddr) -> Link {
    Link::parse(&format!("http://{addr}/#{CODE}")).unwrap()
}

async fn next(link: &Link) -> Result<Vec<u8>, RemoteError> {
    let (path, body) = crate::handoff::remote::RemoteAction::Next
        .to_request()
        .unwrap();
    link.post_remote_lan(path, body).await
}

#[tokio::test]
async fn the_link_follows_the_pc_to_its_new_address() {
    let (addr, site) = start_with(true, true).await;
    let (left, _reserved) = left_address();
    let old = link(left);
    old.search_at(finder_of(&site.owner, addr.port()).await);
    let copy = old.clone();

    next(&old).await.unwrap();
    assert_eq!(site.remote.commands.lock().unwrap().len(), 1);
    let here = old.here();
    assert_eq!(here.info().host, addr.to_string());
    assert_eq!(here.pin_to_keep(), Some(format!("http://{addr}/")));

    // The other copies follow without a search of their own, the state stream too.
    let start = Instant::now();
    next(&copy).await.unwrap();
    let url = copy.events_url().await.unwrap();
    assert!(url.starts_with(&format!("http://{addr}/")), "{url}");
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// Its old address went to another PC with Seaglass, which refuses the code.
#[tokio::test]
async fn the_link_leaves_an_address_taken_by_another_pc() {
    let (addr, site) = start_with(true, true).await;
    let (other, other_site) = start_with(true, true).await;
    other_site.owner.set_code("ZZ23CDEF45GH".into());
    let old = link(other);
    old.search_at(finder_of(&site.owner, addr.port()).await);
    next(&old).await.unwrap();
    assert_eq!(old.here().info().host, addr.to_string());
    assert!(other_site.remote.commands.lock().unwrap().is_empty());
}

/// Its old address went to somebody who does not know sealed calls: an older Seaglass, a router's
/// page. A pinned link leaves it on the probe's answer, without sending it anything.
#[tokio::test]
async fn the_link_leaves_an_address_without_sealed_calls() {
    let (addr, site) = start_with(true, true).await;
    let (other, seen) = super::lan::older_pc().await;
    let old = link(other).relinking(Some(&format!("http://{other}/")));
    old.search_at(finder_of(&site.owner, addr.port()).await);
    next(&old).await.unwrap();
    assert_eq!(old.here().info().host, addr.to_string());
    assert_eq!(*seen.lock().unwrap(), ["GET /api/sealed HTTP/1.1"]);
}

/// Same, with a PC already reached since launch: its address is not probed again, so the sealed
/// call itself gets that answer. The link has no pin, like one read before its PC was updated:
/// it must not fall back to plain HTTP either.
#[tokio::test]
async fn a_pc_reached_since_launch_is_looked_for_too() {
    let older = RemoteError::Other(Link::not_sealed_message());
    for (status, refusal) in [
        ("404 Not Found", older),
        ("405 Method Not Allowed", RemoteError::Unreachable),
    ] {
        // One socket for the PC then for the other device, so that nobody takes the port between.
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let same = socket.try_clone().unwrap();
        for socket in [&socket, &same] {
            // Not shared by the copies on Windows.
            socket.set_nonblocking(true).unwrap();
        }
        let same_address = socket.local_addr().unwrap();
        Link::new_address(same_address);
        let old = link(same_address);
        let pc = Arc::new(RemoteSite {
            owner: Arc::new(Owner::new(CODE.into())),
            remote: FakeRemote::default(),
            changes: None,
        });
        let listener = TcpListener::from_std(socket).unwrap();
        let server = tokio::spawn(serve_site(listener, pc));
        next(&old).await.unwrap();
        server.abort();
        let _ = server.await;

        let seen = super::lan::someone_on(TcpListener::from_std(same).unwrap(), status);
        assert_eq!(next(&old).await, Err(refusal.clone()), "{status}");
        assert_eq!(next(&old).await, Err(refusal), "{status}");
        let (addr, site) = start_with(true, true).await;
        old.search_at(finder_of(&site.owner, addr.port()).await);
        next(&old).await.unwrap();
        assert_eq!(old.here().info().host, addr.to_string());
        assert_eq!(
            *seen.lock().unwrap(),
            ["POST /api/sealed HTTP/1.1"; 3],
            "never the code in clear"
        );
    }
}

/// Linking with an old address (a QR code kept from before): the link made is the right one.
#[tokio::test]
async fn a_new_link_is_made_at_the_address_found() {
    let (addr, site) = start_with(true, true).await;
    let (left, _reserved) = left_address();
    let typed = link(left);
    typed.search_at(finder_of(&site.owner, addr.port()).await);
    let made = typed.check_new().await.unwrap();
    assert_eq!(made.info().host, addr.to_string());
    assert_eq!(made.pin_to_keep(), Some(format!("http://{addr}/")));
}

/// The PC was off, then started: linking it again does not wait for the pause between two
/// searches, nor does a link with another code.
#[tokio::test]
async fn a_new_link_searches_right_after_a_vain_search() {
    let (addr, site) = start_with(true, true).await;
    let (left, _reserved) = left_address();
    let old = link(left);
    let silent = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let SocketAddr::V4(nobody) = silent.local_addr().unwrap() else {
        panic!("IPv4 only");
    };
    old.search_at(nobody);
    assert!(old.find().await.is_none());

    // Started: a call of the same link still waits, a link with a new code does not.
    old.search_at(finder_of(&site.owner, addr.port()).await);
    assert!(old.find().await.is_none());
    let recoded = Link::parse(&format!("http://{}/#ZZ23CDEF45GH", old.info().host)).unwrap();
    site.owner.set_code("ZZ23CDEF45GH".into());
    assert!(recoded.find().await.is_some());

    site.owner.set_code(CODE.into());
    let made = old.check_new().await.unwrap();
    assert_eq!(made.info().host, addr.to_string());
}

/// A phone an hour behind: the PC gives its time, and the question is asked again.
#[tokio::test]
async fn a_phone_out_of_time_still_finds_its_pc() {
    let (addr, site) = start_with(true, true).await;
    let (left, _reserved) = left_address();
    let old = link(left);
    old.search_at(finder_of(&site.owner, addr.port()).await);
    old.skew_clock(-3_600_000);
    next(&old).await.unwrap();
    assert_eq!(old.here().info().host, addr.to_string());
}

/// The PC answers the search but its calls are refused where it says it is: nothing moves, and
/// nothing is searched again right after.
#[tokio::test]
async fn the_link_does_not_move_without_a_sealed_answer() {
    let (_, site) = start_with(true, true).await;
    // The finder names a port where somebody answers in clear.
    let (other, seen) = super::lan::older_pc().await;
    let (left, _reserved) = left_address();
    let old = link(left);
    old.search_at(finder_of(&site.owner, other.port()).await);
    let base = old.info().host;
    assert_eq!(next(&old).await, Err(RemoteError::Unreachable));
    assert_eq!(old.here().info().host, base);
    assert_eq!(
        *seen.lock().unwrap(),
        ["POST /api/sealed HTTP/1.1"],
        "one sealed call, never the code in clear"
    );
    assert_eq!(next(&old).await, Err(RemoteError::Unreachable));
    assert_eq!(seen.lock().unwrap().len(), 1);
}

/// A call served at the known address whose answer was lost is not made twice.
#[tokio::test]
async fn a_pc_that_did_not_move_is_not_called_again() {
    let (addr, site) = start_with(true, true).await;
    let known = link(addr);
    known.search_at(finder_of(&site.owner, addr.port()).await);
    assert!(known.find().await.is_none());
    assert_eq!(known.here().info().host, addr.to_string());
}

/// The PC only answers questions sealed with its code, once each.
#[tokio::test]
async fn the_pc_is_silent_for_anyone_else() {
    let (addr, site) = start_with(false, true).await;
    let finder = finder_of(&site.owner, addr.port()).await;
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let key = LanKey::derive(CODE).unwrap();
    let now = crate::jam::clock::now_ms();
    let mut buf = [0u8; 256];

    let (stranger, _) = sealed::seal_find(&LanKey::derive("ZZ23CDEF45GH").unwrap(), now);
    let (question, nonce) = sealed::seal_find(&key, now);
    for silent in [&stranger[..], b"hello", &[0; 200], &question[1..]] {
        socket.send_to(silent, finder).await.unwrap();
    }
    // Sent last, so its answer coming first means that the others got none.
    socket.send_to(&question, finder).await.unwrap();
    let (len, _) = socket.recv_from(&mut buf).await.unwrap();
    let found = sealed::open_found(&key, &nonce, &buf[..len]).unwrap();
    assert_eq!(
        found,
        Found::Address(SocketAddrV4::new(Ipv4Addr::LOCALHOST, addr.port()))
    );
    socket.send_to(&question, finder).await.unwrap();
    let again = tokio::time::timeout(Duration::from_millis(300), socket.recv_from(&mut buf)).await;
    assert!(again.is_err(), "a replayed question gets no answer");

    // Nor does one too old: the PC's time once, for a phone out of time, then nothing.
    let (old, nonce) = sealed::seal_find(&key, now - 3_600_000);
    socket.send_to(&old, finder).await.unwrap();
    let (len, _) = socket.recv_from(&mut buf).await.unwrap();
    let found = sealed::open_found(&key, &nonce, &buf[..len]).unwrap();
    assert!(matches!(found, Found::Clock(_)), "{found:?}");
    socket.send_to(&old, finder).await.unwrap();
    let again = tokio::time::timeout(Duration::from_millis(300), socket.recv_from(&mut buf)).await;
    assert!(again.is_err(), "nor a replayed old one");

    // Nobody was counted as an intruder: other phones look for their own PC this way.
    assert!(
        site.owner
            .check_code("127.0.0.1".parse().unwrap(), CODE)
            .is_ok()
    );

    // "New code": the old one finds nothing anymore.
    site.owner.set_code("ZZ23CDEF45GH".into());
    let (question, _) = sealed::seal_find(&key, now);
    socket.send_to(&question, finder).await.unwrap();
    let old = tokio::time::timeout(Duration::from_millis(300), socket.recv_from(&mut buf)).await;
    assert!(old.is_err(), "an unlinked phone gets no answer");
}

/// Seconds a live PC side waits to be found.
const LIVE: Duration = Duration::from_secs(40);

/// Live check over a real network, on two devices: this one is found by
/// [`live_phone_finds_the_pc`] on the other (`docs/jam.md`).
#[tokio::test]
#[ignore = "real network: the PC's side"]
async fn live_pc_is_found() {
    let site = Arc::new(RemoteSite {
        owner: Arc::new(Owner::new(CODE.into())),
        remote: FakeRemote::default(),
        changes: None,
    });
    let listener = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = async {
        tokio::join!(
            serve_site(listener, Arc::clone(&site)),
            finder::run(&site.owner, port)
        )
    };
    let _ = tokio::time::timeout(LIVE, server).await;
    assert_eq!(last(&site.remote), Some(Command::Next), "nobody came");
}

/// The other half of [`live_pc_is_found`]: a link whose address answers nobody finds the PC by
/// a real broadcast.
#[tokio::test]
#[ignore = "real network: the phone's side"]
async fn live_phone_finds_the_pc() {
    let (left, _reserved) = left_address();
    let old = link(left);
    old.search_at(SocketAddrV4::new(
        Ipv4Addr::BROADCAST,
        crate::jam::remote::PORT,
    ));
    next(&old).await.unwrap();
    println!("found at {}", old.here().info().host);
}
