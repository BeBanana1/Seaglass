//! The linked phone's calls on the local network, sealed (#220), PC side.
//!
//! Since the in-app remote (#176), the phone reaches its PC on every play/pause, seek and
//! volume step, and on every reconnection of the state stream: in plain HTTP, a passive
//! listener on a shared Wi-Fi would read the owner code within seconds. The phone therefore
//! seals each call with the AEAD of the relay tunnel (`handoff::sealed`), under a key
//! derived from the owner code ([`LanKey`]), and posts it to `POST /api/sealed`. Inside, the
//! request is the same as in plain HTTP (path, code, body): it is served by [`Owner::api`],
//! with the same code check and limits per address.
//!
//! - `X-Jam-Lan` carries the key's id, checked first (a wrong one counts as a wrong code),
//!   so a large body (handoff, history) is only read for the right key.
//! - A request dated more than 5 min away is refused with the PC's time (409 `clock`): the
//!   phone retries once with the offset rather than losing the remote. A nonce already seen
//!   is refused (409 `replay`).
//! - The state stream (`GET /api/events`) cannot carry a header: the phone asks for a
//!   single-use token through a sealed `api/events/token`, valid [`TOKEN_TTL`].
//!
//! The browser remote page (#62) seals its calls the same way (#227, `page/crypto/`).

use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddrV4};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{Owner, Remote};
use crate::handoff::sealed::{self, Found, LanKey, Refused, Replay};
use crate::jam::clock::now_ms;
use crate::jam::http::Response;
use crate::jam::server::SEALED_PATH;

/// What `GET /api/sealed` answers: the phone only seals its calls to a PC that says it.
pub const PROTOCOL: &str = sealed::LAN_PROTOCOL;
/// Life of a state stream token.
pub const TOKEN_TTL: Duration = Duration::from_secs(60);
/// Tokens waiting at most: a phone asks for one per reconnection.
const MAX_TOKENS: usize = 16;

/// The LAN key of the current code, its replay memory and the stream tokens.
#[derive(Default)]
pub struct Lan {
    /// (code, key): derived again when the code changes ("New code").
    key: Mutex<Option<(String, LanKey)>>,
    replay: Mutex<Replay>,
    /// Same, for the phones looking for this PC (#388).
    finds: Mutex<Replay>,
    tokens: Mutex<Tokens>,
}

/// Single-use stream tokens, oldest first.
#[derive(Default)]
struct Tokens(VecDeque<(String, Instant)>);

impl Tokens {
    fn issue(&mut self, now: Instant) -> String {
        self.0.retain(|(_, at)| now.duration_since(*at) < TOKEN_TTL);
        while self.0.len() >= MAX_TOKENS {
            self.0.pop_front();
        }
        let token = sealed::new_token();
        self.0.push_back((token.clone(), now));
        token
    }

    /// True if `given` was issued less than [`TOKEN_TTL`] ago; it is used up either way.
    fn take(&mut self, given: &str, now: Instant) -> bool {
        let Some(i) = self
            .0
            .iter()
            .position(|(t, _)| sealed::same_secret(t, given))
        else {
            return false;
        };
        self.0
            .remove(i)
            .is_some_and(|(_, at)| now.duration_since(at) < TOKEN_TTL)
    }
}

impl Lan {
    /// The key cached for `code`, if it is that code's.
    fn cached(&self, code: &str) -> Option<LanKey> {
        let cached = self.key.lock().ok()?;
        cached
            .as_ref()
            .filter(|(for_code, _)| for_code == code)
            .map(|(_, key)| key.clone())
    }

    fn store(&self, code: String, key: &LanKey) {
        if let Ok(mut cached) = self.key.lock() {
            *cached = Some((code, key.clone()));
        }
    }

    /// A new code (#270): nothing of the old one's is kept.
    pub(super) fn forget(&self) {
        if let Ok(mut cached) = self.key.lock() {
            *cached = None;
        }
        if let Ok(mut replay) = self.replay.lock() {
            *replay = Replay::default();
        }
        if let Ok(mut finds) = self.finds.lock() {
            *finds = Replay::default();
        }
        if let Ok(mut tokens) = self.tokens.lock() {
            tokens.0.clear();
        }
    }
}

impl Owner {
    /// Key of the current code, derived once per code. PBKDF2 takes tens of milliseconds: on
    /// a blocking thread, and never under a lock.
    async fn lan_key(&self) -> Option<LanKey> {
        let code = self.code.lock().ok()?.clone();
        if let Some(key) = self.lan.cached(&code) {
            return Some(key);
        }
        let for_code = code.clone();
        let key = tokio::task::spawn_blocking(move || LanKey::derive(&for_code))
            .await
            .ok()??;
        self.lan.store(code, &key);
        Some(key)
    }

    /// Same, from the head of a large request, where nothing can be awaited: derived on the
    /// spot only if no sealed call came since the start or the last new code (the phone's
    /// first calls are small ones, served by [`Self::lan_key`]).
    fn lan_key_now(&self) -> Option<LanKey> {
        let code = self.code.lock().ok()?.clone();
        if let Some(key) = self.lan.cached(&code) {
            return Some(key);
        }
        let key = LanKey::derive(&code)?;
        self.lan.store(code, &key);
        Some(key)
    }

    /// Blocked address or wrong key id (counted as a wrong code): the error answer.
    fn check_lan_id(
        &self,
        key: Option<LanKey>,
        ip: IpAddr,
        given: Option<&str>,
    ) -> Result<LanKey, Response> {
        let key = key.ok_or_else(|| Response::error(502, "backend"))?;
        let Ok(mut limits) = self.limits.lock() else {
            return Err(Response::error(502, "backend"));
        };
        let now = Instant::now();
        if limits.blocked(ip, now) {
            return Err(Response::error(429, "blocked"));
        }
        if !key.id_matches(given.unwrap_or("")) {
            limits.fail(ip, now);
            return Err(Response::error(401, "code"));
        }
        Ok(key)
    }

    /// Records a failed attempt for `ip` (e.g. an aborted large-body upload, #270).
    pub fn record_failure(&self, ip: IpAddr) {
        if let Ok(mut limits) = self.limits.lock() {
            limits.fail(ip, Instant::now());
        }
    }

    /// A large sealed body is only read for the right key, and only with handoffs on (the
    /// remote control's calls are small).
    pub fn large_sealed(&self, ip: IpAddr, key_id: Option<&str>) -> bool {
        self.handoff_enabled() && self.check_lan_id(self.lan_key_now(), ip, key_id).is_ok()
    }

    /// `POST /api/sealed`: opens the phone's request, serves it as in plain HTTP, seals the
    /// answer.
    pub async fn sealed<R: Remote>(
        &self,
        key_id: Option<&str>,
        packet: &[u8],
        ip: IpAddr,
        remote: &R,
    ) -> Response {
        let key = match self.check_lan_id(self.lan_key().await, ip, key_id) {
            Ok(key) => key,
            Err(response) => return response,
        };
        // Right key id, unreadable packet: damaged, modified on the way, or forged by someone
        // who read the id (in clear) off the network. Counted as a failed attempt (#270), or
        // anyone could make the PC read and try to open bodies without limit.
        let Some((request, nonce)) = sealed::open_lan_request(&key, packet) else {
            self.record_failure(ip);
            return Response::error(400, "packet");
        };
        let now = now_ms();
        let verdict = self
            .lan
            .replay
            .lock()
            .map_err(|_| Refused::Seen)
            .and_then(|mut r| r.check(nonce, request.at, now));
        match verdict {
            Ok(()) => {}
            // Sealed for this request (#270): in clear, anyone on the network could make the
            // phone follow a forged clock, date its next request ahead, keep it and replay it
            // to the PC once that time comes.
            Err(Refused::Stale) => {
                let answer = sealed::Response {
                    status: 409,
                    body: serde_json::json!({ "error": "clock", "now": now }).to_string(),
                };
                return Response::new(
                    200,
                    "application/octet-stream",
                    sealed::seal_lan_response(&key, &nonce, &answer),
                );
            }
            Err(Refused::Seen) => return Response::error(409, "replay"),
        }
        let served = if request.path == SEALED_PATH {
            Response::not_found()
        } else {
            self.api(
                &request.path,
                Some(&request.code),
                request.body.as_bytes(),
                ip,
                remote,
            )
            .await
        };
        let answer = sealed::Response {
            status: served.status,
            body: String::from_utf8_lossy(&served.body).into_owned(),
        };
        Response::new(
            200,
            "application/octet-stream",
            sealed::seal_lan_response(&key, &nonce, &answer),
        )
    }

    /// Answer to a phone looking for this PC (#388), which answers it at `here`. `None`, so
    /// silence, for a packet that does not open: it is not counted as a failed attempt, since
    /// a phone linked to another PC of the same network looks for it in the same way.
    pub async fn find(&self, packet: &[u8], here: SocketAddrV4) -> Option<Vec<u8>> {
        let key = self.lan_key().await?;
        let (at, nonce) = sealed::open_find(&key, packet)?;
        let now = now_ms();
        let verdict = self.lan.finds.lock().ok()?.check(nonce, at, now);
        let found = match verdict {
            Ok(()) => Found::Address(here),
            Err(Refused::Stale) => Found::Clock(now),
            Err(Refused::Seen) => return None,
        };
        Some(sealed::seal_found(&key, &nonce, &found))
    }

    /// `api/events/token`, behind the code: a single-use token for `GET /api/events`.
    pub(super) fn stream_token(&self) -> Response {
        match self.lan.tokens.lock() {
            Ok(mut tokens) => Response::json(
                200,
                &serde_json::json!({ "token": tokens.issue(Instant::now()) }),
            ),
            Err(_) => Response::error(502, "backend"),
        }
    }

    /// `GET /api/events?token=…`: a wrong or expired token counts as a wrong code.
    pub fn take_stream_token(&self, ip: IpAddr, given: &str) -> Result<(), Response> {
        let (Ok(mut tokens), Ok(mut limits)) = (self.lan.tokens.lock(), self.limits.lock()) else {
            return Err(Response::error(502, "backend"));
        };
        let now = Instant::now();
        if limits.blocked(ip, now) {
            return Err(Response::error(429, "blocked"));
        }
        if !tokens.take(given, now) {
            limits.fail(ip, now);
            return Err(Response::error(401, "code"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_single_use_and_expire() {
        let mut tokens = Tokens::default();
        let start = Instant::now();
        let token = tokens.issue(start);
        assert_eq!(token.len(), 32);
        assert!(!tokens.take("0123456789abcdef0123456789abcdef", start));
        assert!(tokens.take(&token, start + Duration::from_secs(1)));
        assert!(!tokens.take(&token, start + Duration::from_secs(1)));

        let late = tokens.issue(start);
        assert!(!tokens.take(&late, start + TOKEN_TTL));
        assert!(tokens.0.is_empty(), "used up even when expired");
    }

    #[test]
    fn waiting_tokens_stay_bounded() {
        let mut tokens = Tokens::default();
        let now = Instant::now();
        let first = tokens.issue(now);
        for _ in 0..MAX_TOKENS {
            tokens.issue(now);
        }
        assert_eq!(tokens.0.len(), MAX_TOKENS);
        assert!(!tokens.take(&first, now));
    }
}
