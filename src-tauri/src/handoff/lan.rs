//! The phone's calls to its PC on the local network, sealed (#220).
//!
//! Each call (link check, handoff, history, remote control, relay route) is sealed with a
//! key derived from the owner code (`sealed::LanKey`) and posted to `POST /api/sealed`; the
//! code never travels in clear, in a header nor in the state stream's URL. The PC's side and
//! the reasons are in `jam/remote/api/lan.rs`.
//!
//! A PC from before this answers 404 to `GET /api/sealed` (a `GET` never costs a failed
//! attempt, unlike a `POST /api/…` without a code): the phone then keeps plain HTTP with it,
//! and says so in the log. Once a PC has answered sealed, the phone never falls back to
//! plain HTTP with it (until the next launch). A refusal for clocks out of step gives the
//! PC's time: the phone retries once with the offset.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde::Deserialize;

use super::sealed::{self, LanKey};
use super::transport::{RemoteError, Unreachable};
use super::{Link, history};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Sealed,
    /// A PC from before #220.
    Plain,
}

/// What the phone learned of a PC (by address) since launch.
#[derive(Debug, Default)]
struct Peer {
    mode: Option<Mode>,
    /// PC's clock minus the phone's, in ms, learned from a `clock` refusal.
    offset_ms: i64,
}

static PEERS: LazyLock<Mutex<HashMap<String, Peer>>> = LazyLock::new(Mutex::default);
/// Key of the last code used, derived once (PBKDF2).
static KEY: Mutex<Option<(String, LanKey)>> = Mutex::new(None);

/// The key of `code`. PBKDF2 takes about 0.1 s on a phone: on a blocking thread, and never
/// under the lock.
async fn lan_key(code: &str) -> Option<LanKey> {
    if let Some(key) = cached_key(code) {
        return Some(key);
    }
    let for_code = code.to_owned();
    let key = tokio::task::spawn_blocking(move || LanKey::derive(&for_code))
        .await
        .ok()??;
    if let Ok(mut cached) = KEY.lock() {
        *cached = Some((code.to_owned(), key.clone()));
    }
    Some(key)
}

fn cached_key(code: &str) -> Option<LanKey> {
    let cached = KEY.lock().ok()?;
    cached
        .as_ref()
        .filter(|(for_code, _)| for_code == code)
        .map(|(_, key)| key.clone())
}

#[derive(Deserialize)]
struct ClockRefusal {
    error: String,
    now: i64,
}

#[derive(Deserialize)]
struct StreamToken {
    token: String,
}

impl Link {
    fn peer<T>(&self, f: impl FnOnce(&mut Peer) -> T) -> Option<T> {
        PEERS
            .lock()
            .ok()
            .map(|mut peers| f(peers.entry(self.base.clone()).or_default()))
    }

    /// Call on the local network, sealed unless the PC predates it: (status, body) of the
    /// PC's answer as in plain HTTP.
    pub(super) async fn post_lan(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        match self.lan_mode().await? {
            Mode::Sealed => self.post_sealed(path, body.as_deref()).await,
            Mode::Plain => self.post_plain(path, body).await,
        }
    }

    /// Does the PC take sealed calls? Asked once per launch with a `GET`.
    async fn lan_mode(&self) -> Result<Mode, Unreachable> {
        if let Some(Some(mode)) = self.peer(|p| p.mode) {
            return Ok(mode);
        }
        let response = Self::lan_client()?
            .get(format!("{}api/sealed", self.base))
            .send()
            .await
            .map_err(|e| {
                tracing::info!("Handoff: PC unreachable on the local network ({e})");
                Unreachable
            })?;
        let status = response.status().as_u16();
        let text = response.text().await.map_err(|_| Unreachable)?;
        let mode = match status {
            200 if text.trim() == sealed::LAN_PROTOCOL => Mode::Sealed,
            404 => {
                tracing::warn!(
                    "Handoff: the computer predates sealed calls, plain HTTP on the local network until it is updated"
                );
                Mode::Plain
            }
            _ => {
                tracing::info!("Handoff: unexpected answer to the protocol probe ({status})");
                return Err(Unreachable);
            }
        };
        self.peer(|p| p.mode = Some(mode));
        Ok(mode)
    }

    async fn post_sealed(
        &self,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        let key = lan_key(&self.code).await.ok_or(Unreachable)?;
        let body = String::from_utf8_lossy(body.unwrap_or_default()).into_owned();
        for retry in [false, true] {
            let offset = self.peer(|p| p.offset_ms).unwrap_or(0);
            let request = sealed::Request {
                at: history::now_ms().saturating_add(offset),
                path: format!("/{path}"),
                code: self.code.clone(),
                body: body.clone(),
            };
            let (packet, nonce) = sealed::seal_lan_request(&key, &request);
            let response = Self::lan_client()?
                .post(format!("{}api/sealed", self.base))
                .header("X-Jam-Lan", key.id())
                .header("Content-Type", "application/octet-stream")
                .body(packet)
                .send()
                .await
                .map_err(|e| {
                    tracing::info!("Handoff: PC unreachable on the local network ({e})");
                    Unreachable
                })?;
            let status = response.status().as_u16();
            let bytes = response.bytes().await.map_err(|_| Unreachable)?;
            match status {
                200 => {
                    let answer =
                        sealed::open_lan_response(&key, &nonce, &bytes).ok_or_else(|| {
                            tracing::warn!("Handoff: unreadable sealed answer from the computer");
                            Unreachable
                        })?;
                    return Ok((answer.status, answer.body.into_bytes()));
                }
                409 if !retry
                    && let Ok(refusal) = serde_json::from_slice::<ClockRefusal>(&bytes)
                    && refusal.error == "clock" =>
                {
                    let offset = refusal.now.saturating_sub(history::now_ms());
                    tracing::info!(
                        "Handoff: the computer's clock is {} s away, following it",
                        offset / 1000
                    );
                    self.peer(|p| p.offset_ms = offset);
                }
                _ => return Ok((status, bytes.to_vec())),
            }
        }
        Err(Unreachable)
    }

    /// URL of the PC's state stream (`GET /api/events`): a single-use token asked through a
    /// sealed call, or the code itself for a PC from before #220. Never log this URL.
    pub(crate) async fn events_url(&self) -> Result<String, RemoteError> {
        match self
            .lan_mode()
            .await
            .map_err(|_| RemoteError::Unreachable)?
        {
            Mode::Plain => Ok(format!("{}api/events?code={}", self.base, self.code)),
            Mode::Sealed => {
                let body = self.post_remote_lan("api/events/token", None).await?;
                let token = serde_json::from_slice::<StreamToken>(&body)
                    .ok()
                    .map(|t| t.token)
                    .filter(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or(RemoteError::Unreachable)?;
                Ok(format!("{}api/events?token={token}", self.base))
            }
        }
    }

    /// Tests: the phone's clock `ms` away from the PC's as far as this link knows.
    #[cfg(test)]
    pub(crate) fn skew_clock(&self, ms: i64) {
        self.peer(|p| p.offset_ms = ms);
    }

    /// Tests: did the phone learn that this PC takes sealed calls?
    #[cfg(test)]
    pub(crate) fn sealed_with(&self) -> Option<bool> {
        self.peer(|p| p.mode.map(|m| m == Mode::Sealed)).flatten()
    }
}
