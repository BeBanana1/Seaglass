//! Remote control served for real (`serve_site`) with a fake player.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::handoff::Link;
use crate::jam::guard::{COMMANDS_PER_MINUTE, MAX_FAILURES};
use crate::jam::remote::RemoteSite;
use crate::jam::server::serve_site;
use crate::jam::testing::{album, track};
use crate::player::volume::Volume as PlayerVolume;

const CODE: &str = "AB23CDEF45GH";
const PLAYLIST: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

#[derive(Default)]
struct FakeRemote {
    commands: Mutex<Vec<Command>>,
    /// Handoffs received (`give`).
    given: Mutex<Vec<Handoff>>,
    /// The PC's listening history (gitea#430), in memory.
    history: std::sync::OnceLock<Arc<crate::store::Store>>,
}

impl FakeRemote {
    fn history(&self) -> &Arc<crate::store::Store> {
        self.history
            .get_or_init(|| Arc::new(crate::store::Store::in_memory().unwrap()))
    }
}

impl Remote for FakeRemote {
    async fn state(&self) -> Result<(PlayerState, QueueView), String> {
        let mut player = PlayerState {
            track: Some(track(7)),
            time_pos: 12.5,
            duration: 200.0,
            volume: PlayerVolume::default(),
            has_next: true,
            has_previous: true,
            ..PlayerState::default()
        };
        // Received commands change the state, like the real player (page preview).
        for command in self.commands.lock().unwrap().iter() {
            match command {
                Command::SetPaused(p) => player.paused = *p,
                Command::Seek(s) => player.time_pos = *s,
                Command::Volume(l) => player.volume.level = *l,
                Command::Muted(m) => player.volume.muted = *m,
                Command::Shuffle(s) => player.shuffle = *s,
                Command::Repeat(r) => player.repeat = *r,
                _ => {}
            }
        }
        let queue = QueueView {
            manual: vec![track(1)],
            upcoming: vec![track(8), track(9)],
            ..QueueView::default()
        };
        Ok((player, queue))
    }

    async fn run(&self, command: Command) -> Result<(), String> {
        self.commands.lock().unwrap().push(command);
        Ok(())
    }

    async fn search(&self, _query: String) -> Result<SearchResults, String> {
        Ok(SearchResults {
            tracks: vec![track(1), track(2)],
            albums: vec![album(40)],
            artists: Vec::new(),
            playlists: vec![playlist()],
        })
    }

    async fn album(&self, id: u64) -> Result<(String, Vec<Track>), String> {
        Ok(if id == 40 {
            ("Album 40".into(), (100..103).map(track).collect())
        } else {
            ("Vide".into(), Vec::new())
        })
    }

    async fn playlist(&self, uuid: String) -> Result<(String, Vec<Track>), String> {
        assert_eq!(uuid, PLAYLIST);
        Ok(("Ma playlist".into(), vec![track(5), track(6)]))
    }

    async fn playlists(&self) -> Result<Vec<PlaylistSummary>, String> {
        Ok(vec![playlist()])
    }

    async fn take_handoff(&self) -> Result<Option<Handoff>, String> {
        // Like the real player: it pauses when handing the playback over.
        self.commands.lock().unwrap().push(Command::SetPaused(true));
        Ok(Some(handoff::sample(200)))
    }

    async fn give_handoff(&self, handoff: Handoff) -> Result<bool, String> {
        self.given.lock().unwrap().push(handoff);
        Ok(true)
    }

    async fn sync_plays(&self, request: SyncRequest) -> Result<SyncResponse, String> {
        crate::handoff::history::answer(self.history(), &request)
            .map(|(response, _)| response)
            .map_err(|e| e.to_string())
    }
}

fn playlist() -> PlaylistSummary {
    PlaylistSummary {
        uuid: PLAYLIST.into(),
        title: "Ma playlist".into(),
        description: None,
        image_url: None,
        number_of_tracks: Some(2),
        duration: None,
        editorial: false,
        mine: true,
    }
}

/// A free address, unknown to the links whatever test had it before.
async fn listen() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    Link::new_address(addr);
    (listener, addr)
}

async fn start() -> (SocketAddr, Arc<RemoteSite<FakeRemote>>) {
    let (listener, addr) = listen().await;
    let site = Arc::new(RemoteSite {
        owner: Arc::new(Owner::new(CODE.into())),
        remote: FakeRemote::default(),
        changes: None,
    });
    tokio::spawn(serve_site(listener, Arc::clone(&site)));
    (addr, site)
}

async fn call(addr: SocketAddr, method: &str, path: &str, code: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Jam-Code: {code}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let status = out[9..12].parse().unwrap();
    let body = out.split_once("\r\n\r\n").unwrap().1.to_owned();
    (status, body)
}

async fn post(addr: SocketAddr, path: &str, body: &str) -> (u16, String) {
    call(addr, "POST", path, CODE, body).await
}

fn last(fake: &FakeRemote) -> Option<Command> {
    fake.commands.lock().unwrap().last().cloned()
}

#[tokio::test]
async fn serves_its_own_page_without_code() {
    let (addr, _site) = start().await;
    let (status, body) = call(addr, "GET", "/", "", "").await;
    assert_eq!(status, 200);
    assert!(body.contains("remote.js"));
    for file in ["/remote.js", "/remote.css", "/jam.css"] {
        assert_eq!(call(addr, "GET", file, "", "").await.0, 200, "{file}");
    }
    // Assembled from every area file (#45): the dictionary first, the startup last.
    let (_, script) = call(addr, "GET", "/remote.js", "", "").await;
    assert!(script.contains("\"use strict\";"));
    let text = script.find("const TEXT = {").unwrap_or(usize::MAX);
    let startup = script.find("// --- Startup").unwrap_or(0);
    assert!(text < startup);
    // Sealed calls only (#227): the library after the dictionary, whose "use strict" opens
    // the script, and the code never in a header.
    let sealing = script.find("var SeaglassSealed=").unwrap_or(0);
    assert!(text < sealing && sealing < startup);
    assert!(!script.contains("X-Jam-Code"));
    // The guests' page is not served here.
    assert_eq!(call(addr, "GET", "/jam.js", "", "").await.0, 404);
}

#[tokio::test]
async fn only_the_owner_code_opens_the_remote() {
    let (addr, site) = start().await;
    let fake = &site.remote;
    // A Jam code (6 characters) or a nearby code opens nothing.
    assert_eq!(call(addr, "POST", "/api/next", "AB23CD", "").await.0, 401);
    assert_eq!(
        call(addr, "POST", "/api/next", "AB23CDEF45GJ", "").await.0,
        401
    );
    assert!(fake.commands.lock().unwrap().is_empty());
    // Case and dashes ignored, as for the Jam.
    assert_eq!(
        call(addr, "POST", "/api/join", "ab23-cdef-45gh", "")
            .await
            .0,
        200
    );
    for _ in 2..MAX_FAILURES {
        assert_eq!(call(addr, "POST", "/api/join", "ZZZZ", "").await.0, 401);
    }
    assert_eq!(call(addr, "POST", "/api/join", CODE, "").await.0, 429);
    let events = format!("/api/events?code={CODE}");
    assert_eq!(call(addr, "GET", &events, "", "").await.0, 429);
}

#[tokio::test]
async fn a_new_code_locks_out_the_old_one() {
    let (addr, site) = start().await;
    site.owner.set_code("ZZ23CDEF45GH".into());
    assert_eq!(post(addr, "/api/join", "").await.0, 401);
    assert_eq!(
        call(addr, "POST", "/api/join", "ZZ23CDEF45GH", "").await.0,
        200
    );
}

#[tokio::test]
async fn transport_commands_reach_the_player() {
    let (addr, site) = start().await;
    let fake = &site.remote;
    let cases: &[(&str, &str, Command)] = &[
        ("/api/pause", r#"{"paused":true}"#, Command::SetPaused(true)),
        ("/api/next", "", Command::Next),
        ("/api/previous", "", Command::Previous),
        ("/api/seek", r#"{"seconds":42.5}"#, Command::Seek(42.5)),
        ("/api/volume", r#"{"level":35}"#, Command::Volume(35)),
        ("/api/mute", r#"{"muted":true}"#, Command::Muted(true)),
        (
            "/api/shuffle",
            r#"{"enabled":true}"#,
            Command::Shuffle(true),
        ),
        (
            "/api/repeat",
            r#"{"mode":"one"}"#,
            Command::Repeat(Repeat::One),
        ),
        (
            "/api/jump",
            r#"{"part":"upcoming","index":1,"trackId":9}"#,
            Command::Jump {
                part: QueuePart::Upcoming,
                index: 1,
                id: TrackId(9),
            },
        ),
        (
            "/api/remove",
            r#"{"trackId":1}"#,
            Command::Remove(TrackId(1)),
        ),
        (
            "/api/play",
            r#"{"trackId":2}"#,
            Command::Play {
                ids: vec![TrackId(2)],
                shuffle: None,
                source: None,
            },
        ),
        (
            "/api/enqueue",
            r#"{"trackId":2,"next":true}"#,
            Command::Enqueue {
                ids: vec![TrackId(2)],
                next: true,
            },
        ),
    ];
    for (path, body, expected) in cases {
        assert_eq!(post(addr, path, body).await, (200, r#"{"ok":true}"#.into()));
        assert_eq!(last(fake).as_ref(), Some(expected), "{path}");
    }
}

#[tokio::test]
async fn bad_values_are_refused() {
    let (addr, site) = start().await;
    let fake = &site.remote;
    for (path, body) in [
        ("/api/seek", r#"{"seconds":-1}"#),
        ("/api/volume", r#"{"level":101}"#),
        ("/api/volume", r#"{"level":-3}"#),
        ("/api/repeat", r#"{"mode":"twice"}"#),
        ("/api/pause", "{}"),
        ("/api/play-playlist", r#"{"uuid":"../users/1"}"#),
    ] {
        assert_eq!(post(addr, path, body).await.0, 400, "{path} {body}");
    }
    assert_eq!(post(addr, "/api/like", "{}").await.0, 404);
    assert!(fake.commands.lock().unwrap().is_empty());
}

#[tokio::test]
async fn albums_and_playlists_play_from_the_start() {
    let (addr, site) = start().await;
    let fake = &site.remote;
    let (status, _) = post(addr, "/api/play-album", r#"{"albumId":40,"shuffle":true}"#).await;
    assert_eq!(status, 200);
    assert_eq!(
        last(fake),
        Some(Command::Play {
            ids: vec![TrackId(100), TrackId(101), TrackId(102)],
            shuffle: Some(true),
            source: Some(PlaySource::Album {
                id: 40,
                title: "Album 40".into()
            }),
        })
    );
    let body = format!(r#"{{"uuid":"{PLAYLIST}"}}"#);
    assert_eq!(post(addr, "/api/play-playlist", &body).await.0, 200);
    assert_eq!(
        last(fake),
        Some(Command::Play {
            ids: vec![TrackId(5), TrackId(6)],
            shuffle: Some(false),
            source: Some(PlaySource::Playlist {
                uuid: PLAYLIST.into(),
                title: "Ma playlist".into()
            }),
        })
    );
    let (status, body) = post(addr, "/api/play-album", r#"{"albumId":41}"#).await;
    assert_eq!((status, body.as_str()), (400, r#"{"error":"empty"}"#));
}

#[tokio::test]
async fn search_and_playlists_are_read_only() {
    let (addr, site) = start().await;
    let fake = &site.remote;
    let (status, body) = post(addr, "/api/search", r#"{"query":" x "}"#).await;
    assert_eq!(status, 200);
    let hits: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(hits["tracks"][1]["title"], "Titre 2 (Live)");
    assert_eq!(hits["albums"][0]["id"], 40);
    assert_eq!(hits["playlists"][0]["uuid"], PLAYLIST);
    let (_, body) = post(addr, "/api/playlists", "").await;
    let list: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(list[0]["title"], "Ma playlist");
    assert!(fake.commands.lock().unwrap().is_empty());
}

#[tokio::test]
async fn commands_are_rate_limited() {
    let (addr, _site) = start().await;
    for _ in 0..COMMANDS_PER_MINUTE {
        assert_eq!(post(addr, "/api/next", "").await.0, 200);
    }
    assert_eq!(post(addr, "/api/next", "").await.0, 429);
    // The state and the search have their own counters.
    assert_eq!(post(addr, "/api/state", "").await.0, 200);
    assert_eq!(post(addr, "/api/search", r#"{"query":"x"}"#).await.0, 200);
}

#[tokio::test]
async fn events_push_the_player_state() {
    let (addr, _site) = start().await;
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET /api/events?code={CODE} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut lines = BufReader::new(s).lines();
    let mut next_data = async || loop {
        let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
            .await
            .expect("no event")
            .unwrap()
            .unwrap();
        if let Some(data) = line.strip_prefix("data: ") {
            return serde_json::from_str::<serde_json::Value>(data).unwrap();
        }
    };
    let first = next_data().await;
    assert_eq!(first["now"]["id"], 7);
    assert_eq!(first["position"], 12);
    assert_eq!(first["paused"], false);
    assert_eq!(first["manual"][0]["id"], 1);
    assert_eq!(first["upcoming"][1]["id"], 9);

    assert_eq!(post(addr, "/api/pause", r#"{"paused":true}"#).await.0, 200);
    assert_eq!(next_data().await["paused"], true);
}

/// "New code" closes the open state streams (#270): an unlinked phone stops receiving the
/// PC's state.
#[tokio::test]
async fn a_new_code_closes_the_state_streams() {
    let (addr, site) = start().await;
    let stream = open_stream(addr).await;
    site.owner.set_code("ZZ23CDEF45GH".into());
    assert!(closes(stream).await, "the stream stayed open");
}

/// So does turning the remote control off (#457), handoffs still on: the PC's state stays there.
#[tokio::test]
async fn turning_the_remote_off_closes_the_state_streams() {
    let (addr, site) = start().await;
    let token = post(addr, "/api/events/token", "").await.1;
    let token: serde_json::Value = serde_json::from_str(&token).unwrap();
    let token = token["token"].as_str().unwrap();
    let events = format!("/api/events?token={token}");

    let stream = open_stream(addr).await;
    site.owner.set_features(true, true);
    site.owner.set_features(false, true);
    assert!(closes(stream).await, "the stream stayed open");
    for path in [events.as_str(), &format!("/api/events?code={CODE}")] {
        assert_eq!(call(addr, "GET", path, "", "").await.0, 404);
    }
    // Back on: what was asked for before is worth nothing.
    site.owner.set_features(true, true);
    assert_eq!(call(addr, "GET", &events, "", "").await.0, 401);
    drop(open_stream(addr).await);
}

type Lines = tokio::io::Lines<BufReader<TcpStream>>;

/// State stream that has received its first state.
async fn open_stream(addr: SocketAddr) -> Lines {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET /api/events?code={CODE} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut lines = BufReader::new(s).lines();
    loop {
        let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
            .await
            .expect("no event")
            .unwrap()
            .unwrap();
        if line.starts_with("data: ") {
            return lines;
        }
    }
}

async fn closes(mut lines: Lines) -> bool {
    let ended = async { while let Ok(Some(_)) = lines.next_line().await {} };
    tokio::time::timeout(Duration::from_secs(5), ended)
        .await
        .is_ok()
}

#[tokio::test]
async fn watch_active_skips_premature_refresh_after_command() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = tokio::sync::watch::channel(0u64);
    let owner = Arc::new(Owner::new(CODE.into()));
    owner.set_watch_active(true);
    let site = Arc::new(RemoteSite {
        owner,
        remote: FakeRemote::default(),
        changes: Some(rx),
    });
    tokio::spawn(serve_site(listener, site));

    let mut s = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET /api/events?code={CODE} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut lines = BufReader::new(s).lines();
    let mut next_data = async |limit| loop {
        let line = tokio::time::timeout(limit, lines.next_line())
            .await
            .ok()?
            .unwrap()
            .unwrap();
        if let Some(data) = line.strip_prefix("data: ") {
            return serde_json::from_str::<serde_json::Value>(data).ok();
        }
    };
    let first = next_data(Duration::from_secs(2)).await.unwrap();
    assert_eq!(first["paused"], false);

    // Command does not wake `refresh` prematurely when `watch` is active.
    assert_eq!(post(addr, "/api/pause", r#"{"paused":true}"#).await.0, 200);
    assert!(next_data(Duration::from_millis(150)).await.is_none());

    // Bumping `watch` (like `Player::emit()`) pushes the updated state right away.
    tx.send_modify(|v| *v += 1);
    let second = next_data(Duration::from_millis(250)).await.unwrap();
    assert_eq!(second["paused"], true);
}

/// Page served with this fake player, to look at it in a browser (30 min):
/// #62: the relay route (and its key) is only given during a pairing window.
#[tokio::test]
async fn the_relay_route_waits_for_a_pairing_window() {
    let (addr, site) = start().await;
    site.owner.set_features(false, true);
    site.owner.set_relay(Some(crate::jam::remote::RelayRoute {
        url: "https://relay.example/d/x".into(),
        key: "k".into(),
    }));
    let refused = (403, r#"{"error":"pairing"}"#.to_owned());
    assert_eq!(post(addr, "/api/relay", "").await, refused);
    site.owner.open_pairing(Duration::from_secs(60));
    let (status, body) = post(addr, "/api/relay", "").await;
    assert_eq!(status, 200);
    assert!(body.contains("relay.example"), "{body}");
    // Window over.
    site.owner.open_pairing(Duration::ZERO);
    assert_eq!(post(addr, "/api/relay", "").await, refused);
    // The rest of the phone's routes do not depend on it.
    assert_eq!(post(addr, "/api/join", "").await.0, 200);
}

/// `cargo test remote_page_preview -- --ignored --nocapture`, then
/// `http://127.0.0.1:47899/#AB23CDEF45GH`.
#[tokio::test]
#[ignore]
async fn remote_page_preview() {
    // The page derives the sealing key with the release's rounds (#227).
    crate::handoff::sealed::TEST_ROUNDS.store(100_000, std::sync::atomic::Ordering::Relaxed);
    let listener = TcpListener::bind("127.0.0.1:47899").await.unwrap();
    let site = Arc::new(RemoteSite {
        owner: Arc::new(Owner::new(CODE.into())),
        remote: FakeRemote::default(),
        changes: None,
    });
    println!("http://127.0.0.1:47899/#{CODE}");
    let _ = tokio::time::timeout(Duration::from_secs(30 * 60), serve_site(listener, site)).await;
}

mod find;
mod handoff;
mod history;
mod lan;
mod tunnel;
