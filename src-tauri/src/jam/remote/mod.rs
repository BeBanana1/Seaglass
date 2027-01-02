//! Remote control (gitea#336): drive the PC's player from a phone's browser, on the local
//! network.
//!
//! Reuses the Jam's server (`server.rs`, HTTP, state stream, safeguards) on a port of its
//! own (47801, otherwise a free one): it runs without a Jam, and the Jam's server knows none
//! of its commands. The owner code (12 characters) is kept from one launch to the next
//! (`commands::remote`): the QR code is only scanned once. The app's side of the API is in
//! `backend.rs`. Desktop only, never through the online relay.

mod api;
mod backend;
mod finder;
mod tunnel;
mod view;

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;

use super::http::Response;
use super::relay::RelayConfig;
use super::server::{STYLE, Site, serve_site};
use super::{ip_towards, lan_ip, qr_svg};
use crate::i18n::{tr, trf};
use crate::player::Cmd;
use crate::store::Store;
use crate::tidal::TidalClient;
pub use api::{OWNER_CODE_LEN, PAIRING_WINDOW};
use api::{Owner, Remote};
use backend::AppRemote;
pub use tunnel::{RelayRoute, TunnelSettings};
pub use view::RemoteView;

/// Preferred port: the address stays the same from one launch to the next (bookmark). Also the
/// UDP port where a phone looks for its PC (#388, `finder.rs`), that one always the same.
pub(crate) const PORT: u16 = 47801;
const SEARCH_LIMIT: u32 = 30;
/// Periodic drift-resync interval for remote clients: real changes wake `push_loop`
/// immediately via `watch` (#189), and clients interpolate position locally.
const REMOTE_PUSH_INTERVAL: Duration = Duration::from_secs(10);

const PAGE: &str = include_str!("page/index.html");
/// `remote.js`, assembled from the page's files by `page/script.rs` (#45).
const SCRIPT: &str = include!("page/script.rs");
const REMOTE_STYLE: &str = include_str!("page/remote.css");

/// New owner code.
pub fn new_code() -> String {
    super::guard::code_of_len(OWNER_CODE_LEN)
}

/// True if `code` is a valid owner code (read back from the settings).
pub fn is_code(code: &str) -> bool {
    super::guard::is_code(code, OWNER_CODE_LEN)
}

/// Running remote control, for Settings › Connections.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct RemoteStatus {
    /// Remote control page and commands served.
    pub remote: bool,
    /// Playback handoffs accepted (gitea#414); the server runs if either is on.
    pub handoff: bool,
    pub url: String,
    pub code: String,
    /// False if no local network address was found (`127.0.0.1`).
    pub lan: bool,
    /// QR code of `url#code` as SVG (black on white).
    pub qr_svg: Option<String>,
    /// End of the last pairing window, ms since the Unix epoch (#62): a phone can learn
    /// the relay route until then. `None` before the first "Link a phone".
    #[cfg_attr(test, ts(type = "number | null"))]
    pub pairing_until: Option<i64>,
    /// A relay is set up (#62): handoffs also work away from home, and "Link a phone" is
    /// worth offering. Read again each time the status is given (Settings › Relay).
    pub relay: bool,
}

/// Listening history served to the linked phone (gitea#430).
pub struct History {
    pub store: Arc<Store>,
    /// Called with the number of listens received and added here.
    pub on_added: Box<dyn Fn(usize) + Send + Sync>,
}

struct Running {
    features: Features,
    code: String,
    /// Port served. The address in front of it is read again for each status (#385).
    port: u16,
    pairing_until: Option<i64>,
    owner: Arc<Owner>,
    task: JoinHandle<()>,
    site: Arc<RemoteSite<AppRemote>>,
    /// Identity on the relay (gitea#430); `None` without a built-in relay key.
    tunnel: Option<TunnelSettings>,
    /// Tunnel open while handoffs are accepted.
    tunnel_task: Option<JoinHandle<()>>,
    /// Relay it goes through.
    tunnel_relay: Option<RelayConfig>,
}

impl Running {
    /// Opens or closes the relay tunnel according to "Accept handoffs".
    fn sync_tunnel(&mut self, handoff: bool) {
        match (handoff, self.tunnel_task.is_some()) {
            (true, false) => {
                let config = RelayConfig::current();
                if let (Some(config), Some(settings)) = (config, self.tunnel.clone()) {
                    self.tunnel_relay = Some(config.clone());
                    self.tunnel_task = Some(tokio::spawn(tunnel::run(
                        config,
                        settings,
                        Arc::clone(&self.site),
                    )));
                }
            }
            (false, true) => {
                if let Some(task) = self.tunnel_task.take() {
                    task.abort();
                }
                self.tunnel_relay = None;
                self.owner.set_relay(None);
            }
            _ => {}
        }
    }

    /// Changes what is served.
    fn serve(&mut self, features: Features) -> RemoteStatus {
        self.owner.set_features(features.remote, features.handoff);
        self.features = features;
        self.sync_tunnel(features.handoff);
        self.owner.refresh.notify_one();
        self.view()
    }

    /// Opens the tunnel again, if it should be open: its settings or its relay have changed.
    fn reopen_tunnel(&mut self) {
        self.sync_tunnel(false);
        self.sync_tunnel(self.features.handoff);
    }

    /// Status for the UI, with the PC's address and whether a relay is set up right now. The
    /// server starts with the app, maybe before the network is up, and the PC's address may change
    /// afterwards: the one read at the start would send the phone nowhere (#385).
    fn view(&self) -> RemoteStatus {
        let (url, lan) = address(lan_ip(), self.port);
        RemoteStatus {
            remote: self.features.remote,
            handoff: self.features.handoff,
            qr_svg: qr_svg(&format!("{url}#{}", self.code)),
            url,
            code: self.code.clone(),
            lan,
            pairing_until: self.pairing_until,
            relay: RelayConfig::current().is_some(),
        }
    }

    /// New tunnel settings (key changed, or identifier and secret too): the tunnel reopens with
    /// them, so the old key no longer opens anything. Unchanged settings keep the tunnel as it is.
    fn replace_tunnel(&mut self, tunnel: Option<TunnelSettings>) {
        if tunnel != self.tunnel {
            self.tunnel = tunnel;
            self.reopen_tunnel();
        }
    }

    fn stop(self) {
        self.task.abort();
        if let Some(task) = self.tunnel_task {
            task.abort();
        }
    }
}

#[derive(Default)]
pub struct RemoteState(Mutex<Option<Running>>);

impl RemoteState {
    pub fn status(&self) -> Option<RemoteStatus> {
        let slot = self.0.lock().ok()?;
        slot.as_ref().map(Running::view)
    }

    /// Serves the remote control and / or handoffs with `code`: starts the server, or changes
    /// what the running one serves. Both false stop it (`None`).
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        &self,
        code: String,
        tidal: Arc<TidalClient>,
        player: mpsc::Sender<Cmd>,
        changes: Option<watch::Receiver<u64>>,
        history: Option<History>,
        tunnel: Option<TunnelSettings>,
        features: Features,
    ) -> Result<Option<RemoteStatus>, String> {
        if cfg!(mobile) {
            return Err(tr(
                "la télécommande n'existe que sur l'ordinateur",
                "the remote is only available on the computer",
            )
            .to_owned());
        }
        if !features.any() {
            self.stop();
            return Ok(None);
        }
        if let Some(status) = self.set_features(features) {
            return Ok(Some(status));
        }
        let (listener, port) = listen().await?;
        let owner = Arc::new(Owner::new(code.clone()));
        owner.set_features(features.remote, features.handoff);
        owner.set_watch_active(changes.is_some());
        let site = Arc::new(RemoteSite {
            owner: Arc::clone(&owner),
            remote: AppRemote {
                tidal,
                player,
                history: history.map(Arc::new),
            },
            changes,
        });
        let task = {
            let (site, owner) = (Arc::clone(&site), Arc::clone(&owner));
            tokio::spawn(async move {
                tokio::join!(serve_site(listener, site), finder::run(&owner, port));
            })
        };
        let mut slot = self
            .0
            .lock()
            .map_err(|_| tr("télécommande indisponible", "remote unavailable").to_owned())?;
        // Two starts at the same time: the first server stays, and serves what the last one asks.
        if let Some(running) = slot.as_mut() {
            task.abort();
            return Ok(Some(running.serve(features)));
        }
        tracing::info!("Remote control started");
        let mut running = Running {
            features,
            code,
            port,
            pairing_until: None,
            owner,
            task,
            site,
            tunnel,
            tunnel_task: None,
            tunnel_relay: None,
        };
        running.sync_tunnel(features.handoff);
        let view = running.view();
        *slot = Some(running);
        Ok(Some(view))
    }

    /// Changes what the running server serves; `None` if it is not running.
    fn set_features(&self, features: Features) -> Option<RemoteStatus> {
        let mut slot = self.0.lock().ok()?;
        slot.as_mut().map(|running| running.serve(features))
    }

    /// The relay in Settings has changed: the tunnel moves to it (#457), or closes if there is
    /// none anymore.
    pub fn relay_changed(&self) {
        if let Ok(mut slot) = self.0.lock()
            && let Some(running) = slot.as_mut()
            && running.tunnel_relay != RelayConfig::current()
        {
            running.reopen_tunnel();
        }
    }

    /// Replaces the running remote control's code: phones already paired will have to scan
    /// the new QR code.
    pub fn set_code(&self, code: String, tunnel: Option<TunnelSettings>) -> Option<RemoteStatus> {
        let mut slot = self.0.lock().ok()?;
        let running = slot.as_mut()?;
        running.owner.set_code(code.clone());
        running.replace_tunnel(tunnel);
        running.code = code;
        Some(running.view())
    }

    /// "Link a phone" (#62): reopens the tunnel with `tunnel` (a new key) and opens the
    /// pairing window, during which a phone on the local network can learn the relay
    /// route. `None` if the server is not running.
    pub fn open_pairing(&self, tunnel: Option<TunnelSettings>) -> Option<RemoteStatus> {
        let mut slot = self.0.lock().ok()?;
        let running = slot.as_mut()?;
        running.replace_tunnel(tunnel);
        running.owner.open_pairing(PAIRING_WINDOW);
        let length = i64::try_from(PAIRING_WINDOW.as_millis()).unwrap_or(i64::MAX);
        running.pairing_until = Some(crate::jam::clock::now_ms() + length);
        Some(running.view())
    }

    /// Stops the remote control: port closed, pages cut off.
    pub fn stop(&self) {
        if let Some(running) = self.0.lock().ok().and_then(|mut s| s.take()) {
            running.stop();
            tracing::info!("Remote control stopped");
        }
    }
}

/// What the remote control's server serves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Features {
    /// Remote control page and commands (gitea#336).
    pub remote: bool,
    /// Playback handoffs to and from the Android app (gitea#414).
    pub handoff: bool,
}

impl Features {
    pub fn any(self) -> bool {
        self.remote || self.handoff
    }
}

/// Opens the remote control's port, on every interface: listener and port.
async fn listen() -> Result<(TcpListener, u16), String> {
    let failed = |e: std::io::Error| {
        trf!(
            "télécommande impossible à démarrer : {}",
            "could not start the remote: {}",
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
    Ok((listener, port))
}

/// Address to open on the phone, and whether it is on the local network (`127.0.0.1` otherwise).
fn address(ip: Option<IpAddr>, port: u16) -> (String, bool) {
    let host = ip.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    (format!("http://{host}:{port}/"), ip.is_some())
}

/// Remote control page and API, plugged into the shared server.
struct RemoteSite<R> {
    owner: Arc<Owner>,
    remote: R,
    changes: Option<watch::Receiver<u64>>,
}

impl<R: Remote> Site for RemoteSite<R> {
    fn file(&self, path: &str) -> Option<Response> {
        // Tells the linked phone this PC takes sealed calls (#220), even with handoffs only.
        if path == super::server::SEALED_PATH {
            return Some(Response::new(
                200,
                "text/plain; charset=utf-8",
                api::lan::PROTOCOL,
            ));
        }
        if !self.owner.remote_enabled() {
            return None;
        }
        match path {
            "/" => Some(Response::new(200, "text/html; charset=utf-8", PAGE)),
            "/remote.js" => Some(Response::new(200, "text/javascript; charset=utf-8", SCRIPT)),
            // The Jam page's styles, then the remote control's own.
            "/jam.css" => Some(Response::new(200, "text/css; charset=utf-8", STYLE)),
            "/remote.css" => Some(Response::new(200, "text/css; charset=utf-8", REMOTE_STYLE)),
            _ => None,
        }
    }

    fn check_code(&self, ip: IpAddr, given: &str) -> Result<(), Response> {
        self.owner.check_code(ip, given)
    }

    async fn api(&self, path: &str, code: Option<&str>, body: &[u8], ip: IpAddr) -> Response {
        self.owner.api(path, code, body, ip, &self.remote).await
    }

    async fn state_json(&self) -> Option<String> {
        self.owner.state_json(&self.remote).await
    }

    fn refresh(&self) -> &Notify {
        &self.owner.refresh
    }

    fn large_body(&self, path: &str) -> bool {
        matches!(path, "/api/handoff/give" | api::HISTORY_PATH) && self.owner.handoff_enabled()
    }

    fn changes(&self) -> Option<watch::Receiver<u64>> {
        self.changes.clone()
    }

    fn push_interval(&self) -> Duration {
        REMOTE_PUSH_INTERVAL
    }

    async fn sealed(&self, key_id: Option<&str>, body: &[u8], ip: IpAddr) -> Response {
        self.owner.sealed(key_id, body, ip, &self.remote).await
    }

    fn large_sealed(&self, ip: IpAddr, key_id: Option<&str>) -> bool {
        self.owner.large_sealed(ip, key_id)
    }

    fn large_aborted(&self, ip: IpAddr) {
        self.owner.record_failure(ip);
    }

    /// The linked phone (#220) and the browser page (#227) open it with a single-use token;
    /// the code is still accepted for the app's versions from before #220.
    fn check_stream(&self, ip: IpAddr, query: &str) -> Result<(), Response> {
        // Handoffs only: a stream would stay open and silent, for nothing.
        if !self.owner.remote_enabled() {
            return Err(Response::not_found());
        }
        match super::http::query_param(query, "token") {
            Some(token) => self.owner.take_stream_token(ip, token),
            None => self.check_code(ip, super::http::query_param(query, "code").unwrap_or("")),
        }
    }

    fn revocations(&self) -> Option<watch::Receiver<u64>> {
        Some(self.owner.revocations())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_codes_are_long_and_checked() {
        let code = new_code();
        assert_eq!(code.len(), OWNER_CODE_LEN);
        assert!(is_code(&code));
        assert!(!is_code("AB23CD"));
        assert!(!is_code("AB23CD0O1IAB"));
    }

    #[test]
    fn the_address_follows_the_network() {
        let lan = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 105));
        assert_eq!(
            address(Some(lan), PORT),
            ("http://192.168.1.105:47801/".to_owned(), true)
        );
        // Started before the network was up: only this computer, until the next status.
        assert_eq!(
            address(None, PORT),
            ("http://127.0.0.1:47801/".to_owned(), false)
        );
    }
    // No test of `to_cmd`: dropping a `Cmd` in a test pulls in the notification area code,
    // and the Windows test binary no longer starts (`docs/android.md`).
}
