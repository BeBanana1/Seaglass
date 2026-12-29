//! Jam (gitea#25): guests add tracks to the host's queue from a web page, with no app or
//! account. Only the host's machine plays.
//!
//! Two modes, same rules (`api.rs`), and the app's side of them in `backend.rs`:
//! - **Online** (`relay.rs`): the app connects to the relay (`relay/`), guests open
//!   `https://<relay>/j/<id>/`, with no shared Wi-Fi. Relay built in or chosen in Settings
//!   (gitea#452, `relay_settings.rs`).
//! - **Local network** (`server.rs`): the app opens a port (47800, otherwise a free one).
//!   Desktop only: on a phone on mobile data (or sharing its connection), the address would
//!   be useless, and the app opens no port on Android.
//!
//! The access code is drawn for each Jam; stopping makes the code invalid. The QR code
//! carries the address and the code (after `#`, never sent to the server or logged).

mod api;
mod backend;
mod clock;
mod guard;
mod guests;
mod http;
mod lan;
mod members;
mod protocol;
mod relay;
pub mod relay_settings;
pub mod remote;
mod rules;
mod server;
#[cfg(test)]
pub(crate) mod testing;
mod view;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qrcode::QrCode;
use qrcode::render::svg;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use lan::{ip_towards, lan_ip};

use crate::i18n::{tr, trf};
use crate::player::Cmd;
use crate::tidal::TidalClient;
use api::Core;
use backend::AppBackend;
use guests::Guests;
use members::GuestInfo;
use relay::{RelayConfig, RelayEvent};
pub use rules::JamRules;

/// Preferred port: the address stays the same from one Jam to the next (guests' bookmark).
const PORT: u16 = 47800;
const SEARCH_LIMIT: u32 = 30;
/// The relay has this long to be told that the Jam is over: beyond, it waits for a resume that
/// will not come and closes the Jam itself.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// Same when the app quits (#449), where the user waits for it.
#[cfg_attr(mobile, allow(dead_code))]
const QUIT_TIMEOUT: Duration = Duration::from_secs(1);
/// Event to the host's UI: `GuestsUpdate` (names on the tracks, guests).
const GUESTS_EVENT: &str = "jam-guests";
/// Event to the host's UI: `JamStatus` (relay connection, address changed).
const STATUS_EVENT: &str = "jam-status";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum JamMode {
    Online,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../src/lib/bindings/",
        rename = "JamConnection"
    )
)]
pub enum Connection {
    Connecting,
    Online,
    Reconnecting,
    /// Final refusal by the relay (key): the Jam stays shown until "Stop".
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct JamInfo {
    pub mode: JamMode,
    /// Address to give the guests; `None` until the relay has answered.
    pub url: Option<String>,
    pub code: String,
    /// Local network: false if no network address was found (`127.0.0.1`).
    pub lan: bool,
    /// QR code of `url#code` as SVG (black on white), `None` without an address.
    pub qr_svg: Option<String>,
    pub connection: Connection,
    /// Reason for a reconnection or a failure, translated.
    pub reason: Option<String>,
}

/// State of the Jam for the host's UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct JamStatus {
    #[serde(flatten)]
    pub info: JamInfo,
    /// Name of the guest on each track the Jam added.
    #[cfg_attr(test, ts(type = "Record<string, string>"))]
    pub guests: HashMap<u64, String>,
    /// The host's rules (gitea#222, gitea#288), kept from one Jam to the next.
    pub rules: JamRules,
    /// Guests may add (suspension specific to the Jam, gitea#288).
    pub adds_open: bool,
    /// Guests who added, banned ones included (gitea#288).
    pub members: Vec<GuestInfo>,
}

/// Payload of the `jam-guests` event.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../src/lib/bindings/",
        rename = "JamGuestsUpdate"
    )
)]
struct GuestsUpdate {
    #[cfg_attr(test, ts(type = "Record<string, string>"))]
    guests: HashMap<u64, String>,
    members: Vec<GuestInfo>,
}

struct Running {
    info: Arc<Mutex<JamInfo>>,
    core: Arc<Core>,
    backend: Arc<AppBackend>,
    task: JoinHandle<()>,
    /// Asks the relay connection to close the Jam there (online Jam only).
    stop: watch::Sender<bool>,
}

type Parts = (Arc<Mutex<JamInfo>>, Arc<Core>, Arc<AppBackend>);

fn status_of(info: &Mutex<JamInfo>, core: &Core) -> Option<JamStatus> {
    Some(JamStatus {
        info: info.lock().ok()?.clone(),
        guests: core.guest_names(),
        rules: core.rules(),
        adds_open: core.adds_open(),
        members: core.members(),
    })
}

/// "Jam" setting (gitea#452): off, it disappears from the UI and no longer starts.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// True if a relay can be used (address and key): the online Jam is offered.
pub fn online_available() -> bool {
    RelayConfig::current().is_some()
}

#[derive(Default)]
pub struct JamState(Mutex<Option<Running>>);

impl JamState {
    pub fn status(&self) -> Option<JamStatus> {
        let slot = self.0.lock().ok()?;
        let running = slot.as_ref()?;
        status_of(&running.info, &running.core)
    }

    /// The host's rules (gitea#222, gitea#288), applied to the running Jam if there is one.
    pub async fn set_rules(&self, rules: JamRules) -> Option<JamStatus> {
        let (info, core, backend) = self.parts()?;
        core.set_rules(rules);
        core.apply_votes(backend.as_ref()).await;
        status_of(&info, &core)
    }

    /// The running Jam, to act on it without holding the lock.
    fn parts(&self) -> Option<Parts> {
        let slot = self.0.lock().ok()?;
        let running = slot.as_ref()?;
        Some((
            Arc::clone(&running.info),
            Arc::clone(&running.core),
            Arc::clone(&running.backend),
        ))
    }

    /// Suspends or reopens the guests' additions (gitea#288).
    pub fn set_adds_open(&self, open: bool) -> Option<JamStatus> {
        let slot = self.0.lock().ok()?;
        let running = slot.as_ref()?;
        running.core.set_adds_open(open);
        status_of(&running.info, &running.core)
    }

    /// Bans a guest (their pending tracks are removed) or lets them back in (gitea#288).
    pub async fn set_guest_banned(&self, id: u32, banned: bool) -> Option<JamStatus> {
        let (info, core, backend) = self.parts()?;
        core.set_banned(id, banned, backend.as_ref()).await;
        status_of(&info, &core)
    }

    /// Starts the Jam, or returns the one already running.
    pub async fn start(
        &self,
        mode: JamMode,
        rules: JamRules,
        app: AppHandle,
        tidal: Arc<TidalClient>,
        player: mpsc::Sender<Cmd>,
        changes: Option<watch::Receiver<u64>>,
    ) -> Result<JamStatus, String> {
        if let Some(status) = self.status() {
            return Ok(status);
        }
        if !enabled() {
            return Err(tr(
                "la Jam est désactivée dans les Réglages",
                "the Jam is turned off in Settings",
            )
            .to_owned());
        }
        let code = guard::new_code();
        let guests: Arc<Mutex<Guests>> = Arc::default();
        // Local network: one address = one device, a ban blocks it too (gitea#288).
        let ban_ips = mode == JamMode::Local;
        let core = Arc::new(Core::with_rules(
            code.clone(),
            Arc::clone(&guests),
            rules,
            ban_ips,
        ));
        let backend = Arc::new(AppBackend {
            app: app.clone(),
            tidal,
            player,
        });
        let (stop, stopped) = watch::channel(false);
        let (info, task) = match mode {
            JamMode::Local if cfg!(mobile) => {
                return Err(tr(
                    "la Jam sur le réseau local n'existe que sur l'ordinateur",
                    "the local network Jam is only available on the computer",
                )
                .to_owned());
            }
            JamMode::Local => {
                let (listener, url, lan) = listen().await?;
                let info = JamInfo {
                    mode,
                    qr_svg: qr_svg(&format!("{url}#{code}")),
                    url: Some(url),
                    code: code.clone(),
                    lan,
                    connection: Connection::Online,
                    reason: None,
                };
                let info = Arc::new(Mutex::new(info));
                let task = tokio::spawn(server::serve(
                    listener,
                    Arc::clone(&core),
                    Arc::clone(&backend),
                    changes,
                ));
                (info, task)
            }
            JamMode::Online => {
                let config = RelayConfig::current().ok_or_else(|| {
                    tr(
                        "Jam en ligne indisponible : relais non configuré",
                        "online Jam unavailable: no relay configured",
                    )
                    .to_owned()
                })?;
                let info = Arc::new(Mutex::new(JamInfo {
                    mode,
                    url: None,
                    code: code.clone(),
                    lan: true,
                    qr_svg: None,
                    connection: Connection::Connecting,
                    reason: None,
                }));
                let notify = relay_notify(app, Arc::clone(&info), Arc::clone(&core));
                let task = tokio::spawn(relay::run(
                    config,
                    code,
                    Arc::clone(&core),
                    Arc::clone(&backend),
                    changes,
                    stopped,
                    notify,
                ));
                (info, task)
            }
        };
        let mut slot = self
            .0
            .lock()
            .map_err(|_| tr("Jam indisponible", "Jam unavailable").to_owned())?;
        // Two starts at the same time: the first one stays.
        if slot.is_some() {
            task.abort();
            drop(slot);
            return self
                .status()
                .ok_or_else(|| tr("Jam indisponible", "Jam unavailable").to_owned());
        }
        tracing::info!("Jam started ({mode:?})");
        let status = status_of(&info, &core);
        *slot = Some(Running {
            info,
            core,
            backend,
            task,
            stop,
        });
        status.ok_or_else(|| tr("Jam indisponible", "Jam unavailable").to_owned())
    }

    /// Stops the Jam: port closed, or Jam closed on the relay (#410), code invalid.
    pub fn stop(&self) {
        if let Some(task) = self.end() {
            tauri::async_runtime::spawn(closed(task, CLOSE_TIMEOUT));
        }
    }

    /// Same when the app quits (#449): the relay is being told while the rest is put away, then
    /// [`Closing::wait`] gives it the time left.
    #[cfg_attr(mobile, allow(dead_code))]
    pub fn quit(&self) -> Closing {
        Closing(self.end().map(|task| closing(task, QUIT_TIMEOUT)))
    }

    /// Ends the running Jam. An online one is told to close: returns its task, over once the relay
    /// has answered.
    fn end(&self) -> Option<JoinHandle<()>> {
        let running = self.0.lock().ok()?.take()?;
        tracing::info!("Jam stopped");
        let Running {
            info, task, stop, ..
        } = running;
        if info.lock().is_ok_and(|info| info.mode == JamMode::Local) {
            task.abort();
            return None;
        }
        stop.send_replace(true);
        Some(task)
    }
}

/// Waits for the end of `task` for `limit` at most, then ends it. `false`: it was not over.
async fn closed(mut task: JoinHandle<()>, limit: Duration) -> bool {
    let over = tokio::time::timeout(limit, &mut task).await.is_ok();
    if !over {
        task.abort();
    }
    over
}

/// Follows the end of `task` from the runtime: the thread that quits may be one of its own, where
/// blocking on a future panics.
#[cfg_attr(mobile, allow(dead_code))]
fn closing(task: JoinHandle<()>, limit: Duration) -> std::sync::mpsc::Receiver<bool> {
    let (over, wait) = std::sync::mpsc::channel();
    tauri::async_runtime::spawn(async move {
        let _ = over.send(closed(task, limit).await);
    });
    wait
}

/// A Jam being closed on the relay while the app quits; nothing without an online Jam.
#[cfg_attr(mobile, allow(dead_code))]
#[must_use = "the process may end before the relay is told"]
pub struct Closing(Option<std::sync::mpsc::Receiver<bool>>);

impl Closing {
    /// Blocks until the relay was told, `QUIT_TIMEOUT` after the start at most: beyond, it closes
    /// the Jam itself in the end.
    #[cfg_attr(mobile, allow(dead_code))]
    pub fn wait(self) {
        if let Some(over) = self.0
            && over.recv_timeout(QUIT_TIMEOUT) != Ok(true)
        {
            tracing::warn!("Jam not closed on the relay before quitting");
        }
    }
}

/// Opens the local Jam's port: listener, address to give, local address found.
async fn listen() -> Result<(TcpListener, String, bool), String> {
    let failed = |e: std::io::Error| {
        trf!(
            "Jam impossible à démarrer : {}",
            "could not start the Jam: {}",
            e
        )
    };
    let listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT)).await {
        Ok(l) => l,
        Err(_) => TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
            .await
            .map_err(failed)?,
    };
    let port = listener.local_addr().map_err(failed)?.port();
    let ip = lan_ip();
    let url = format!(
        "http://{}:{port}/",
        ip.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
    );
    Ok((listener, url, ip.is_some()))
}

/// Keeps `JamInfo` up to date from the relay connection and tells the UI.
fn relay_notify(app: AppHandle, info: Arc<Mutex<JamInfo>>, core: Arc<Core>) -> relay::Notify {
    Arc::new(move |event| {
        let changed = match info.lock() {
            Ok(mut info) => apply(&mut info, event),
            Err(_) => false,
        };
        if changed
            && let Some(status) = status_of(&info, &core)
            && let Err(e) = app.emit(STATUS_EVENT, status)
        {
            tracing::warn!("Jam: {e}");
        }
    })
}

/// Applies a relay event; true if the UI must be told.
fn apply(info: &mut JamInfo, event: RelayEvent) -> bool {
    let before = info.clone();
    match event {
        RelayEvent::Connecting => {
            if info.url.is_none() {
                info.connection = Connection::Connecting;
            }
        }
        RelayEvent::Ready { url, .. } => {
            if info.url.as_deref() != Some(&url) {
                info.qr_svg = qr_svg(&format!("{url}#{}", info.code));
                info.url = Some(url);
            }
            info.connection = Connection::Online;
            info.reason = None;
        }
        RelayEvent::Lost { reason } => {
            info.connection = if info.url.is_some() {
                Connection::Reconnecting
            } else {
                Connection::Connecting
            };
            info.reason = reason;
        }
        RelayEvent::Failed { reason } => {
            info.connection = Connection::Failed;
            info.reason = Some(reason);
        }
    }
    *info != before
}

/// SVG without the XML declaration (inserted as is in the Settings page).
fn qr_svg(text: &str) -> Option<String> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    let svg = code
        .render::<svg::Color>()
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .quiet_zone(true)
        .build();
    svg.find("<svg").map(|i| svg[i..].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_code_is_a_bare_svg() {
        let svg = qr_svg("http://192.168.1.20:47800/#AB23CD").unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("#ffffff"));
        assert!(!svg.contains("<?xml"));
    }

    /// Quitting (#449) waits for the relay to be told, not for one that does not answer. Without
    /// `JamState`: dropping one in a test would pull in the notification area code, and the
    /// Windows test binary no longer starts (comctl32 v6).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn quitting_waits_for_the_relay_but_not_for_long() {
        let wait = |task, limit| {
            let start = std::time::Instant::now();
            let over = closing(task, limit).recv_timeout(Duration::from_secs(5));
            (over, start.elapsed())
        };
        let told = tokio::spawn(tokio::time::sleep(Duration::from_millis(50)));
        let (over, took) = wait(told, Duration::from_secs(5));
        assert_eq!(over, Ok(true));
        assert!(took >= Duration::from_millis(40) && took < Duration::from_secs(4));

        let silent = tokio::spawn(std::future::pending());
        let task = silent.abort_handle();
        let (over, took) = wait(silent, Duration::from_millis(50));
        assert_eq!(over, Ok(false));
        assert!(took < Duration::from_secs(4));
        while !task.is_finished() {
            tokio::task::yield_now().await;
        }
    }

    fn online() -> JamInfo {
        JamInfo {
            mode: JamMode::Online,
            url: None,
            code: "AB23CD".into(),
            lan: true,
            qr_svg: None,
            connection: Connection::Connecting,
            reason: None,
        }
    }

    #[test]
    fn relay_events_drive_the_status() {
        let mut info = online();
        assert!(!apply(&mut info, RelayEvent::Connecting));
        let url = "https://jam.example/j/abc/".to_owned();
        assert!(apply(
            &mut info,
            RelayEvent::Ready {
                url: url.clone(),
                resumed: false
            }
        ));
        assert_eq!(info.connection, Connection::Online);
        assert!(info.qr_svg.is_some());

        // Disconnected: the same address stays shown during the reconnection.
        assert!(apply(&mut info, RelayEvent::Lost { reason: None }));
        assert_eq!(info.connection, Connection::Reconnecting);
        assert!(!apply(&mut info, RelayEvent::Connecting));
        assert_eq!(info.url.as_deref(), Some(url.as_str()));

        // Resume impossible: new address, new QR code.
        let qr = info.qr_svg.clone();
        assert!(apply(
            &mut info,
            RelayEvent::Ready {
                url: "https://jam.example/j/def/".into(),
                resumed: false
            }
        ));
        assert_ne!(info.qr_svg, qr);

        assert!(apply(
            &mut info,
            RelayEvent::Failed {
                reason: "clé".into()
            }
        ));
        assert_eq!(info.connection, Connection::Failed);
    }
}
