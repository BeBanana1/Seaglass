//! The phone's calls to its PC on the local network, sealed (#220).
//!
//! Each call (link check, handoff, history, remote control, relay route) is sealed with a
//! key derived from the owner code (`sealed::LanKey`) and posted to `POST /api/sealed`; the
//! code never travels in clear, in a header nor in the state stream's URL. The PC's side and
//! the reasons are in `jam/remote/api/lan.rs`.
//!
//! A PC from before this answers 404 to `GET /api/sealed` (a `GET` never costs a failed
//! attempt, unlike a `POST /api/…` without a code): the phone then keeps plain HTTP with it,
//! and says so in the log. Once a PC has answered sealed, the stored link keeps it (#226,
//! `credentials.rs`): from then on a 404 there is refused rather than followed, since an
//! active attacker on the network could answer it to read the code in plain HTTP. Linking
//! the same PC again keeps it ([`Link::relinking`]); only "Unlink" forgets it, after which
//! linking asks the PC afresh. A refusal for clocks out of step gives the
//! PC's time: the phone retries once with the offset.
//!
//! A call that finds nobody at the known address, or something else than the PC, looks for it on
//! the network (#388, `find.rs`) and is made again if it was elsewhere.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde::Deserialize;

use super::sealed::{self, LanKey};
use super::transport::{MAX_ANSWER, NOT_SEALED, RemoteError, Unreachable, read_capped, refused};
use super::{LanPin, Link, credentials, history};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Sealed,
    /// A PC from before #220.
    Plain,
    /// Plain HTTP with a PC that has answered sealed before (#226): refused, never kept.
    Refused,
}

/// What a refused call answers in place of the PC (`transport::refusal` explains it).
const NOT_SEALED_BODY: &[u8] = br#"{"error":"sealed"}"#;
/// Most bytes read from the `GET api/sealed` probe (#270): its answer is the protocol name.
const MAX_PROBE: usize = 1024;

/// What the phone learned of a PC (by address) since launch.
#[derive(Debug, Default)]
struct Peer {
    mode: Option<Mode>,
    /// PC's clock minus the phone's, in ms, learned from a `clock` refusal.
    offset_ms: i64,
}

static PEERS: LazyLock<Mutex<HashMap<String, Peer>>> = LazyLock::new(Mutex::default);

/// "Unlink": what was learned of every PC is forgotten.
pub(super) fn forget_all() {
    if let Ok(mut peers) = PEERS.lock() {
        peers.clear();
    }
}
/// Key of the last code used, derived once (PBKDF2).
static KEY: Mutex<Option<(String, LanKey)>> = Mutex::new(None);

/// The key of `code`. PBKDF2 takes about 0.1 s on a phone: on a blocking thread, and never
/// under the lock.
pub(super) async fn lan_key(code: &str) -> Option<LanKey> {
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

    /// The PC's time as far as this link knows, to date a request with.
    pub(super) fn pc_now_ms(&self) -> i64 {
        let offset = self.peer(|p| p.offset_ms).unwrap_or(0);
        history::now_ms().saturating_add(offset)
    }

    /// Whether this answer refuses the request for its date: the PC's time is then followed, and
    /// the request worth sending again once. Only for a **sealed** answer (#270): in clear, anyone
    /// on the way could give the phone a forged clock.
    pub(super) fn follow_clock(&self, answer: &sealed::Response) -> bool {
        if answer.status != 409 {
            return false;
        }
        let Ok(refusal) = serde_json::from_str::<ClockRefusal>(&answer.body) else {
            return false;
        };
        if refusal.error != "clock" {
            return false;
        }
        let offset = refusal.now.saturating_sub(history::now_ms());
        tracing::info!(
            "Handoff: the computer's clock is {} s away, following it",
            offset / 1000
        );
        self.set_clock_offset(offset);
        true
    }

    pub(super) fn set_clock_offset(&self, ms: i64) {
        self.peer(|p| p.offset_ms = ms);
    }

    /// The PC of `from`, found here (#388): its clock is known already.
    pub(super) fn copy_clock(&self, from: &Self) {
        if let Some(offset) = from.peer(|p| p.offset_ms) {
            self.set_clock_offset(offset);
        }
    }

    /// The PC has answered a sealed call at this address.
    pub(super) fn set_sealed(&self) {
        self.peer(|p| p.mode = Some(Mode::Sealed));
    }

    /// Call on the local network, wherever the PC is now: (status, body) of its answer as in
    /// plain HTTP.
    ///
    /// Nobody there, a wrong code or plain HTTP refused: that address may be another device's
    /// by now, so the PC is looked for (#388). The call is only made again if it was elsewhere:
    /// it may have been served here, its answer lost.
    pub(super) async fn post_lan(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        let link = self.here();
        let answer = link.post_known(path, body.clone()).await;
        if !matches!(answer, Err(Unreachable) | Ok((401 | NOT_SEALED, _))) {
            return answer;
        }
        match link.find().await {
            Some(found) => found.post_known(path, body).await,
            None => answer,
        }
    }

    /// Call at the address of this link, sealed unless the PC predates it.
    async fn post_known(
        &self,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        match self.lan_mode().await? {
            Mode::Sealed => self.post_sealed(path, body.as_deref()).await,
            Mode::Plain => self.post_plain(path, body).await,
            Mode::Refused => Ok((NOT_SEALED, NOT_SEALED_BODY.to_vec())),
        }
    }

    /// Checks a link being made: the PC is asked afresh whether it takes sealed calls (a 404
    /// is still refused if the link is pinned, [`Self::relinking`]), and `credentials::save`
    /// keeps its answer. Returns the link to keep: at another address if the PC was found there
    /// (#388), with an old QR code for example.
    pub async fn check_new(&self) -> Result<Self, String> {
        if let Ok(mut peers) = PEERS.lock() {
            peers.remove(&self.base);
        }
        self.forget_search();
        self.check().await?;
        Ok(self.here())
    }

    /// Link being made (typed, pasted, scanned), pinned if `pinned_base`, the stored pin, is
    /// its address. Linking the same PC again must not drop the pin: that is what a user
    /// does after a refusal, and an attacker answering 404 meanwhile would then read the code
    /// in plain HTTP. Only "Unlink" forgets it. Never written from `lan.rs` (`stored` stays
    /// false): `credentials::save` keeps it with the link.
    pub fn relinking(self, pinned_base: Option<&str>) -> Self {
        let lan = LanPin {
            stored: false,
            sealed: pinned_base == Some(self.base.as_str()),
        };
        Self { lan, ..self }
    }

    /// Link read from the credential store, pinned if `pinned_base` is its address.
    pub(super) fn loaded(self, pinned_base: Option<&str>) -> Self {
        let lan = LanPin {
            stored: true,
            sealed: pinned_base == Some(self.base.as_str()),
        };
        Self { lan, ..self }
    }

    /// Address to pin when saving this link: the PC answered sealed (while checking it).
    pub(crate) fn pin_to_keep(&self) -> Option<String> {
        let sealed = self.lan.sealed || self.peer(|p| p.mode) == Some(Some(Mode::Sealed));
        sealed.then(|| self.base.clone())
    }

    /// Does the PC take sealed calls? Asked once per launch with a `GET`.
    async fn lan_mode(&self) -> Result<Mode, Unreachable> {
        match self.peer(|p| p.mode).flatten() {
            // Learned by a link made again since, without the pin: this one keeps it.
            Some(Mode::Plain) if self.lan.sealed => return Ok(self.refuse_plain()),
            Some(mode) => return Ok(mode),
            None => {}
        }
        let response = Self::lan_client()?
            .get(format!("{}api/sealed", self.base))
            .send()
            .await
            .map_err(|e| {
                tracing::info!(
                    "Handoff: PC unreachable on the local network ({})",
                    e.without_url()
                );
                Unreachable
            })?;
        let status = response.status().as_u16();
        let text = read_capped(response, MAX_PROBE).await.ok_or(Unreachable)?;
        let text = String::from_utf8_lossy(&text);
        let mode = match status {
            200 if text.trim() == sealed::LAN_PROTOCOL => Mode::Sealed,
            404 if self.lan.sealed => return Ok(self.refuse_plain()),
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
        if mode == Mode::Sealed && self.lan.stored && !self.lan.sealed {
            // Linked before #220 or before the PC was updated: pinned from now on.
            match credentials::save_pin(self.base.clone()).await {
                Ok(()) => tracing::info!("Handoff: the computer takes sealed calls, kept"),
                Err(e) => tracing::warn!("Handoff: could not keep the sealed-calls pin ({e})"),
            }
        }
        Ok(mode)
    }

    /// The PC answered sealed before and no longer does: an attacker on the network may be
    /// answering for it. Nothing is sent in plain HTTP.
    fn refuse_plain(&self) -> Mode {
        tracing::warn!(
            "Handoff: the computer took sealed calls before and no longer does, call refused"
        );
        Mode::Refused
    }

    pub(super) async fn post_sealed(
        &self,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<(u16, Vec<u8>), Unreachable> {
        let key = lan_key(&self.code).await.ok_or(Unreachable)?;
        let body = String::from_utf8_lossy(body.unwrap_or_default()).into_owned();
        for retry in [false, true] {
            let request = sealed::Request {
                at: self.pc_now_ms(),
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
                    tracing::info!(
                        "Handoff: PC unreachable on the local network ({})",
                        e.without_url()
                    );
                    Unreachable
                })?;
            let status = response.status().as_u16();
            let bytes = read_capped(response, MAX_ANSWER).await.ok_or(Unreachable)?;
            match status {
                200 => {}
                // What a PC refuses in clear (`Owner::sealed`). A plain `409 clock` is not
                // followed (#270): only the PC can seal one.
                400 | 401 | 409 | 429 | 502 => return Ok((status, bytes)),
                // Never the PC, whose 404s are sealed (#388): read as the same answers to the
                // probe of `lan_mode`. What is known of the PC is kept: asked again, a link
                // without the pin would take the 404 for an older PC and send it the code.
                404 => {
                    tracing::warn!("Handoff: sealed calls unknown at the computer's address");
                    return Ok((NOT_SEALED, NOT_SEALED_BODY.to_vec()));
                }
                _ => {
                    tracing::info!("Handoff: unexpected answer to a sealed call ({status})");
                    return Err(Unreachable);
                }
            }
            let answer = sealed::open_lan_response(&key, &nonce, &bytes).ok_or_else(|| {
                tracing::warn!("Handoff: unreadable sealed answer from the computer");
                Unreachable
            })?;
            if retry || !self.follow_clock(&answer) {
                return Ok((answer.status, answer.body.into_bytes()));
            }
        }
        Err(Unreachable)
    }

    /// URL of the PC's state stream (`GET /api/events`): a single-use token asked through a
    /// sealed call, or the code itself for a PC from before #220. Never log this URL.
    pub(crate) async fn events_url(&self) -> Result<String, RemoteError> {
        let link = self.here();
        match link
            .lan_mode()
            .await
            .map_err(|_| RemoteError::Unreachable)?
        {
            Mode::Plain => Ok(format!("{}api/events?code={}", link.base, link.code)),
            Mode::Refused => Err(RemoteError::Other(refused(NOT_SEALED, NOT_SEALED_BODY))),
            Mode::Sealed => {
                let body = self.post_remote_lan("api/events/token", None).await?;
                let token = serde_json::from_slice::<StreamToken>(&body)
                    .ok()
                    .map(|t| t.token)
                    .filter(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or(RemoteError::Unreachable)?;
                // The call for the token may have found the PC elsewhere.
                Ok(format!("{}api/events?token={token}", self.here().base))
            }
        }
    }

    /// Tests: see [`Link::new_address`].
    #[cfg(test)]
    pub(super) fn forget_peer(base: &str) {
        PEERS.lock().unwrap().remove(base);
    }

    /// Tests: the phone's clock `ms` away from the PC's as far as this link knows.
    #[cfg(test)]
    pub(crate) fn skew_clock(&self, ms: i64) {
        self.peer(|p| p.offset_ms = ms);
    }

    /// Tests: what a call refused for plain HTTP says.
    #[cfg(test)]
    pub(crate) fn not_sealed_message() -> String {
        refused(NOT_SEALED, NOT_SEALED_BODY)
    }

    /// Tests: did the phone learn that this PC takes sealed calls?
    #[cfg(test)]
    pub(crate) fn sealed_with(&self) -> Option<bool> {
        self.peer(|p| p.mode.map(|m| m == Mode::Sealed)).flatten()
    }
}
