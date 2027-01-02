//! Calls to the linked PC: local network, then the encrypted relay, and messages for its
//! refusals.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;

use super::{Link, local_network, sealed};
use crate::i18n::{tr, trf};
use crate::jam::remote::RelayRoute;

/// Local network: past this, the PC is off or elsewhere.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Through the relay: mobile network, and the relay waits up to 30 s for the PC.
const RELAY_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const RELAY_TIMEOUT: Duration = Duration::from_secs(45);

/// The last call only reached the PC through the relay: the next ones try it first
/// (otherwise each call would wait 4 s for the local network), until the next launch or
/// until the relay stops answering.
pub(super) static PREFER_RELAY: AtomicBool = AtomicBool::new(false);

/// Status of a call refused by the phone itself: plain HTTP with a PC that answered sealed
/// calls before (#226, `lan.rs`). Never sent by a PC; a refusal, so no relay either.
pub(super) const NOT_SEALED: u16 = 426;

/// Most bytes read from an answer of the PC or the relay (#270): the largest handoff measured is
/// about 2.8 MiB sealed (3.8 MiB in base64 through the relay). Past it, the answer is dropped
/// rather than buffered whole.
pub(super) const MAX_ANSWER: usize = 8 * 1024 * 1024;

/// Reads `response` up to `max` bytes; `None` past it or on a read error.
pub(super) async fn read_capped(mut response: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|n| n > u64::try_from(max).unwrap_or(u64::MAX))
    {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > max - body.len() {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    Some(body)
}

impl Link {
    /// Local network, then the relay if it is known (or the other way round if the last
    /// call only went through the relay).
    pub(super) async fn post(&self, path: &str, body: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
        self.post_with_transport(path, body)
            .await
            .map(|(body, _)| body)
    }

    /// Like [`Self::post`], also reporting whether the local network answered (`true`).
    pub(super) async fn post_with_transport(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(Vec<u8>, bool), String> {
        let (answer, via_lan) = match &self.relay {
            None => (self.post_lan(path, body).await, true),
            Some(route) if PREFER_RELAY.load(Ordering::Relaxed) => {
                match self.post_relay(route, path, body.as_deref()).await {
                    Err(Unreachable) => (
                        self.post_lan(path, body).await.inspect(|_| {
                            PREFER_RELAY.store(false, Ordering::Relaxed);
                        }),
                        true,
                    ),
                    answer => (answer, false),
                }
            }
            Some(route) => match self.post_lan(path, body.clone()).await {
                Err(Unreachable) => {
                    let answer = self.post_relay(route, path, body.as_deref()).await;
                    if answer.is_ok() {
                        tracing::info!("Handoff: computer reached through the relay");
                        PREFER_RELAY.store(true, Ordering::Relaxed);
                    }
                    (answer, false)
                }
                answer => (answer, true),
            },
        };
        let Ok((status, body)) = answer else {
            return Err(not_reached().await);
        };
        if status == 200 {
            return Ok((body, via_lan));
        }
        Err(refused(status, &body))
    }

    /// Local network only, for remote control (#176): never falls back to the relay.
    pub(crate) async fn post_remote_lan(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, RemoteError> {
        let (status, body) = self
            .post_lan(path, body)
            .await
            .map_err(|_| RemoteError::Unreachable)?;
        match status {
            200 => Ok(body),
            401 => Err(RemoteError::CodeRefused),
            404 => Err(RemoteError::RemoteDisabled),
            429 => Err(RemoteError::RateLimited),
            _ => Err(RemoteError::Other(refused(status, &body))),
        }
    }

    /// Current remote playback state fetched over the local network (#176).
    pub async fn fetch_remote_view_lan(
        &self,
    ) -> Result<crate::jam::remote::RemoteView, RemoteError> {
        let body = self.post_remote_lan("api/state", None).await?;
        serde_json::from_slice(&body).map_err(|e| {
            tracing::warn!("Remote control: unreadable state ({e})");
            RemoteError::Unreachable
        })
    }

    pub(crate) fn lan_stream_client() -> Option<reqwest::Client> {
        static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
        CLIENT.get_or_init(|| build_lan_client(false)).clone()
    }

    /// Client of the calls on the local network (with a request timeout).
    pub(super) fn lan_client() -> Result<&'static reqwest::Client, Unreachable> {
        static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
        CLIENT
            .get_or_init(|| build_lan_client(true))
            .as_ref()
            .ok_or(Unreachable)
    }

    /// Plain HTTP, the code in `X-Jam-Code`: only for a PC from before sealed calls (#220,
    /// `lan.rs`).
    pub(super) async fn post_plain(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        let client = Self::lan_client()?;
        let mut request = client
            .post(format!("{}{path}", self.base))
            .header("X-Jam-Code", &self.code);
        if let Some(body) = body {
            request = request
                .header("Content-Type", "application/json")
                .body(body);
        }
        let response = request.send().await.map_err(|e| {
            tracing::info!(
                "Handoff: PC unreachable on the local network ({})",
                e.without_url()
            );
            Unreachable
        })?;
        let status = response.status().as_u16();
        let body = read_capped(response, MAX_ANSWER).await.ok_or(Unreachable)?;
        Ok((status, body))
    }

    /// Same call, encrypted, through the PC's tunnel on the relay. Sent again once with the PC's
    /// time if the clocks are out of step (#350), like on the local network (`lan.rs`).
    async fn post_relay(
        &self,
        route: &RelayRoute,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        let mut answer = self.post_relay_once(route, path, body).await?;
        if self.follow_clock(&answer) {
            answer = self.post_relay_once(route, path, body).await?;
        }
        Ok((answer.status, answer.body.into_bytes()))
    }

    /// Client of the calls through the relay, kept like `lan_client` (#350).
    fn relay_client() -> Result<&'static reqwest::Client, Unreachable> {
        static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
        CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .connect_timeout(RELAY_CONNECT_TIMEOUT)
                    .timeout(RELAY_TIMEOUT)
                    .redirect(reqwest::redirect::Policy::none())
                    .https_only(!cfg!(test))
                    .build()
                    .ok()
            })
            .as_ref()
            .ok_or(Unreachable)
    }

    async fn post_relay_once(
        &self,
        route: &RelayRoute,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<sealed::Response, Unreachable> {
        let url = super::valid_relay_url(&route.url).ok_or(Unreachable)?;
        let key = sealed::TunnelKey::parse(&route.key).ok_or(Unreachable)?;
        let tunnel = url.path().rsplit('/').next().unwrap_or_default().to_owned();
        let request = sealed::Request {
            at: self.pc_now_ms(),
            path: format!("/{path}"),
            code: self.code.clone(),
            body: String::from_utf8_lossy(body.unwrap_or_default()).into_owned(),
        };
        let (packet, nonce) = sealed::seal_request(&key, &tunnel, &request);
        let response = Self::relay_client()?
            .post(url)
            .header("Content-Type", "text/plain")
            .body(packet)
            .send()
            .await
            .map_err(|e| {
                tracing::info!("Handoff: relay unreachable ({})", e.without_url());
                Unreachable
            })?;
        let status = response.status().as_u16();
        let text = read_capped(response, MAX_ANSWER)
            .await
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or(Unreachable)?;
        match status {
            200 => sealed::open_response(&key, &tunnel, &nonce, &text).ok_or_else(|| {
                tracing::warn!("Handoff: unreadable answer from the relay");
                Unreachable
            }),
            // Key refused by the PC ("Link a phone" since, or "New code" before the tunnel's
            // address changed with it): same effect as a refused code.
            403 => Ok(sealed::Response {
                status: 401,
                body: r#"{"error":"code"}"#.to_owned(),
            }),
            _ => {
                tracing::info!("Handoff: PC not on the relay ({status})");
                Err(Unreachable)
            }
        }
    }
}

fn build_lan_client(with_request_timeout: bool) -> Option<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy();
    if with_request_timeout {
        builder = builder.timeout(REQUEST_TIMEOUT);
    }
    builder.build().ok()
}

/// Neither the local network nor the relay reached the PC.
#[derive(Debug)]
pub(super) struct Unreachable;

/// Outcome of a LAN-only remote control request (#176).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteError {
    Unreachable,
    RemoteDisabled,
    CodeRefused,
    RateLimited,
    Other(String),
}

impl RemoteError {
    pub fn is_fatal(&self) -> bool {
        matches!(self, Self::RemoteDisabled | Self::CodeRefused)
    }

    pub async fn message(&self) -> String {
        match self {
            Self::Unreachable if local_network::missing().await => local_network::refused(),
            Self::Unreachable => tr(
                "ordinateur injoignable sur le réseau local : vérifiez que le téléphone et l'ordinateur sont sur le même Wi-Fi avec Seaglass ouvert, que l'adresse est toujours celle de Réglages › Connexions › Télécommande sur l'ordinateur, et que son pare-feu autorise Seaglass",
                "computer unreachable on the local network: check that the phone and computer are on the same Wi-Fi with Seaglass open, that the address is still the one in Settings › Connections › Remote on the computer, and that its firewall allows Seaglass",
            )
            .to_owned(),
            Self::RemoteDisabled => tr(
                "la télécommande n'est pas activée sur l'ordinateur (Réglages › Connexions › Télécommande)",
                "remote control is not turned on on the computer (Settings › Connections › Remote)",
            )
            .to_owned(),
            Self::CodeRefused => refusal(401, "code"),
            Self::RateLimited => refusal(429, "slow"),
            Self::Other(msg) => msg.clone(),
        }
    }
}

/// Message for an error answer from the PC.
pub(super) fn refused(status: u16, body: &[u8]) -> String {
    let kind = serde_json::from_slice::<ErrorBody>(body)
        .map(|b| b.error)
        .unwrap_or_default();
    tracing::info!("Handoff: refused by the PC ({status} {kind})");
    refusal(status, &kind)
}

#[derive(Deserialize)]
struct ErrorBody {
    #[serde(default)]
    error: String,
}

/// Message for a call that got no answer: Android may be the one blocking it (#385).
pub(super) async fn not_reached() -> String {
    if local_network::missing().await {
        local_network::refused()
    } else {
        unreachable_pc()
    }
}

pub(super) fn unreachable_pc() -> String {
    tr(
        "ordinateur injoignable : il doit être allumé avec Seaglass ouvert et autorisé par son pare-feu (et sur le même réseau tant qu'il n'y a pas été joint une fois)",
        "computer unreachable: it must be on with Seaglass open and allowed by its firewall (and on the same network until it has been reached there once)",
    )
    .to_owned()
}

/// Message for a refusal by the PC (HTTP status and error kind of the remote control API).
fn refusal(status: u16, kind: &str) -> String {
    match (status, kind) {
        (401, _) => tr(
            "code refusé : liez de nouveau l'ordinateur",
            "code refused: link the computer again",
        ),
        (403, "handoff") => tr(
            "l'ordinateur n'accepte pas les transferts (Réglages › Connexions)",
            "the computer does not accept transfers (Settings › Connections)",
        ),
        (409, "idle") => tr(
            "rien ne joue sur l'ordinateur",
            "nothing is playing on the computer",
        ),
        (429, _) => tr(
            "trop d'essais, réessayez plus tard",
            "too many attempts, try again later",
        ),
        (404, _) => tr(
            "cet ordinateur ne connaît pas les transferts : mettez Seaglass à jour",
            "this computer does not support transfers: update Seaglass",
        ),
        (NOT_SEALED, "sealed") => tr(
            "l'ordinateur ne répond plus en chiffré sur le réseau local : appel refusé pour ne pas envoyer le code en clair. Mettez Seaglass à jour sur l'ordinateur ; s'il est à jour, un autre appareil du réseau se fait peut-être passer pour lui. Si vous y avez remis une version plus ancienne exprès, déliez l'ordinateur puis liez-le à nouveau",
            "the computer no longer answers sealed calls on the local network: call refused so the code is not sent in clear. Update Seaglass on the computer; if it is up to date, another device on the network may be posing as it. If you put an older version back on it on purpose, unlink the computer, then link it again",
        ),
        _ => return trf!("transfert refusé ({})", "transfer refused ({})", status),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::{read_capped, refusal};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn serve_once(raw: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(raw.as_bytes()).await;
            }
        });
        format!("http://{addr}/")
    }

    #[tokio::test]
    async fn read_capped_enforces_content_length_and_chunked_limits() {
        let ok_url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello").await;
        let resp = reqwest::get(&ok_url).await.unwrap();
        assert_eq!(
            read_capped(resp, 5).await.as_deref(),
            Some(b"hello".as_slice())
        );

        let big_url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nhelloo").await;
        let resp = reqwest::get(&big_url).await.unwrap();
        assert_eq!(read_capped(resp, 5).await, None);

        let chunked_url =
            serve_once("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n")
                .await;
        let resp = reqwest::get(&chunked_url).await.unwrap();
        assert_eq!(read_capped(resp, 5).await, None);
    }

    #[test]
    fn refusals_are_explained() {
        assert_ne!(refusal(403, "handoff"), refusal(403, "banned"));
        assert_ne!(refusal(409, "idle"), refusal(401, "code"));
        assert!(refusal(500, "backend").contains("500"));
        assert!(!refusal(super::NOT_SEALED, "sealed").contains("426"));
    }
}
