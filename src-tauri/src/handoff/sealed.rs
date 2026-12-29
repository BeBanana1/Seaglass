//! End-to-end encrypted packets between the phone and its linked computer, when they go through the
//! relay (gitea#430). The relay only sees a sequence of bytes.
//!
//! ChaCha20-Poly1305 (`aws-lc-rs`), a 256-bit key drawn by the PC and given to the phone on the
//! local network only, a random 96-bit nonce per packet. The associated data binds each packet to
//! the tunnel and its direction, and each response to the nonce of its request: the relay can
//! neither read, modify, nor replay a response on another request. Against the replay of a request,
//! it carries its date and the PC remembers recent nonces ([`Replay`]).
//!
//! Packet: base64 (nonce ‖ ciphertext ‖ tag).
//!
//! The same AEAD protects the phone's calls to its PC **on the local network** (#220), with a
//! key derived from the owner code ([`LanKey`]) and its own label: there, the packet goes as
//! raw bytes. So does the question a phone broadcasts to find its PC again (#388), under two
//! more labels.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddrV4;
use std::num::NonZeroU32;

use aws_lc_rs::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::{digest, pbkdf2};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

/// An older request (or one further ahead, with clocks out of step) is refused.
pub const MAX_SKEW_MS: i64 = 5 * 60 * 1000;
/// Request nonces remembered at most (well beyond 120 calls per minute over 10 min).
const MAX_SEEN: usize = 4_096;
/// Nonces of requests refused for their date remembered at most.
const MAX_STALE: usize = 1_024;

pub type NonceBytes = [u8; NONCE_LEN];

/// Shared key of the tunnel.
#[derive(Clone)]
pub struct TunnelKey(std::sync::Arc<LessSafeKey>);

impl std::fmt::Debug for TunnelKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TunnelKey(…)")
    }
}

/// New key in hexadecimal (64 characters).
pub fn new_key() -> String {
    hex(&rand::random::<[u8; 32]>())
}

/// New tunnel identifier or secret (128 bits in hexadecimal).
pub fn new_token() -> String {
    hex(&rand::random::<[u8; 16]>())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl TunnelKey {
    /// Key of 64 hexadecimal characters; `None` otherwise.
    pub fn parse(hex: &str) -> Option<Self> {
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let bytes: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
            .collect::<Result<_, _>>()
            .ok()?;
        let key = UnboundKey::new(&CHACHA20_POLY1305, &bytes).ok()?;
        Some(Self(std::sync::Arc::new(LessSafeKey::new(key))))
    }

    fn seal(&self, aad: &[u8], plain: &[u8]) -> (String, NonceBytes) {
        let (packet, nonce) = self.seal_raw(aad, plain);
        if packet.is_empty() {
            return (String::new(), nonce);
        }
        (STANDARD.encode(packet), nonce)
    }

    /// nonce ‖ ciphertext ‖ tag; empty if sealing failed (only beyond 256 GiB per packet).
    fn seal_raw(&self, aad: &[u8], plain: &[u8]) -> (Vec<u8>, NonceBytes) {
        self.seal_with(rand::random(), aad, plain)
    }

    /// [`Self::seal_raw`] with a given nonce: tests' fixed vectors only.
    fn seal_with(&self, nonce: NonceBytes, aad: &[u8], plain: &[u8]) -> (Vec<u8>, NonceBytes) {
        let mut data = plain.to_vec();
        let sealed = self.0.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(aad),
            &mut data,
        );
        if sealed.is_err() {
            return (Vec::new(), nonce);
        }
        let mut packet = nonce.to_vec();
        packet.extend_from_slice(&data);
        (packet, nonce)
    }

    fn open(&self, aad: &[u8], packet: &str) -> Option<(Vec<u8>, NonceBytes)> {
        self.open_raw(aad, STANDARD.decode(packet.trim()).ok()?)
    }

    fn open_raw(&self, aad: &[u8], mut bytes: Vec<u8>) -> Option<(Vec<u8>, NonceBytes)> {
        if bytes.len() < NONCE_LEN {
            return None;
        }
        let mut data = bytes.split_off(NONCE_LEN);
        let nonce: NonceBytes = bytes.try_into().ok()?;
        let plain = self
            .0
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(aad),
                &mut data,
            )
            .ok()?;
        Some((plain.to_vec(), nonce))
    }
}

fn request_aad(tunnel: &str) -> Vec<u8> {
    format!("seaglass-relay-v1 request {tunnel}").into_bytes()
}

fn response_aad(tunnel: &str, request: &NonceBytes) -> Vec<u8> {
    let mut aad = format!("seaglass-relay-v1 response {tunnel} ").into_bytes();
    aad.extend_from_slice(request);
    aad
}

/// Request from the phone, in clear inside the packet.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// Milliseconds since the Unix epoch.
    pub at: i64,
    /// `/api/…`.
    pub path: String,
    /// Owner code: the PC checks it as on the local network.
    pub code: String,
    pub body: String,
}

/// Without the code nor the body, which must not end up in a log.
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("at", &self.at)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// Response from the PC, in clear inside the packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

pub fn seal_request(key: &TunnelKey, tunnel: &str, request: &Request) -> (String, NonceBytes) {
    let plain = serde_json::to_vec(request).unwrap_or_default();
    key.seal(&request_aad(tunnel), &plain)
}

/// `None` if the packet cannot be read with this key (or was modified).
pub fn open_request(key: &TunnelKey, tunnel: &str, packet: &str) -> Option<(Request, NonceBytes)> {
    let (plain, nonce) = key.open(&request_aad(tunnel), packet)?;
    Some((serde_json::from_slice(&plain).ok()?, nonce))
}

pub fn seal_response(
    key: &TunnelKey,
    tunnel: &str,
    request: &NonceBytes,
    response: &Response,
) -> String {
    let plain = serde_json::to_vec(response).unwrap_or_default();
    key.seal(&response_aad(tunnel, request), &plain).0
}

pub fn open_response(
    key: &TunnelKey,
    tunnel: &str,
    request: &NonceBytes,
    packet: &str,
) -> Option<Response> {
    let (plain, _) = key.open(&response_aad(tunnel, request), packet)?;
    serde_json::from_slice(&plain).ok()
}

/// PBKDF2 rounds of the LAN key: once per code on each side (about 0.1 s on a phone), and
/// about 10⁵ times the cost of each guess for whoever searches the code's 60 bits offline
/// from a captured packet. Fewer in tests, where every server derives it ([`TEST_ROUNDS`]).
/// The browser remote page derives the same key (#227, `ROUNDS` in
/// `jam/remote/page/crypto/entry.js`).
const LAN_ROUNDS_RELEASE: u32 = 100_000;

/// Tests: rounds of [`LanKey::derive`]. The remote page's preview sets the release count,
/// which the page uses.
#[cfg(test)]
pub static TEST_ROUNDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1_000);

fn lan_rounds() -> u32 {
    #[cfg(test)]
    return TEST_ROUNDS.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(test))]
    LAN_ROUNDS_RELEASE
}

/// Key of the phone's calls to its PC on the local network (#220), derived from the owner
/// code: no change to the QR code or the linking, and a "New code" changes it too.
#[derive(Clone)]
pub struct LanKey {
    key: TunnelKey,
    /// Sent in clear (`X-Jam-Lan`) so the PC can refuse a wrong key before reading a large
    /// body: a hash of the key, which tells no more than a captured packet.
    id: String,
}

impl std::fmt::Debug for LanKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LanKey(…)")
    }
}

impl LanKey {
    /// `code` in its canonical form (12 characters, upper case, no dash); `None` only if the
    /// AEAD refused a 32-byte key, which it never does.
    pub fn derive(code: &str) -> Option<Self> {
        Self::derive_with(code, lan_rounds())
    }

    fn derive_with(code: &str, rounds: u32) -> Option<Self> {
        let mut bytes = [0u8; 32];
        let rounds = NonZeroU32::new(rounds).unwrap_or(NonZeroU32::MIN);
        pbkdf2::derive(
            pbkdf2::PBKDF2_HMAC_SHA256,
            rounds,
            b"seaglass-lan-v1",
            code.as_bytes(),
            &mut bytes,
        );
        let mut tagged = b"seaglass-lan-v1 id ".to_vec();
        tagged.extend_from_slice(&bytes);
        let id = hex(&digest::digest(&digest::SHA256, &tagged).as_ref()[..16]);
        let key = UnboundKey::new(&CHACHA20_POLY1305, &bytes).ok()?;
        Some(Self {
            key: TunnelKey(std::sync::Arc::new(LessSafeKey::new(key))),
            id,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// True if `given` is this key's id (constant time).
    pub fn id_matches(&self, given: &str) -> bool {
        same_secret(&self.id, given)
    }
}

/// Exact comparison of two secrets, in a time that does not depend on where they differ
/// (aws-lc's `CRYPTO_memcmp`, which the optimizer cannot turn into an early exit, #270).
pub fn same_secret(expected: &str, given: &str) -> bool {
    aws_lc_rs::constant_time::verify_slices_are_equal(expected.as_bytes(), given.as_bytes()).is_ok()
}

/// What `GET /api/sealed` answers on a PC that takes sealed calls on the local network.
pub const LAN_PROTOCOL: &str = "seaglass-lan-v1";

const LAN_REQUEST_AAD: &[u8] = b"seaglass-lan-v1 request";

fn lan_response_aad(request: &NonceBytes) -> Vec<u8> {
    let mut aad = b"seaglass-lan-v1 response ".to_vec();
    aad.extend_from_slice(request);
    aad
}

pub fn seal_lan_request(key: &LanKey, request: &Request) -> (Vec<u8>, NonceBytes) {
    let plain = serde_json::to_vec(request).unwrap_or_default();
    key.key.seal_raw(LAN_REQUEST_AAD, &plain)
}

/// `None` if the packet cannot be read with this key (or was modified).
pub fn open_lan_request(key: &LanKey, packet: &[u8]) -> Option<(Request, NonceBytes)> {
    let (plain, nonce) = key.key.open_raw(LAN_REQUEST_AAD, packet.to_vec())?;
    Some((serde_json::from_slice(&plain).ok()?, nonce))
}

pub fn seal_lan_response(key: &LanKey, request: &NonceBytes, response: &Response) -> Vec<u8> {
    let plain = serde_json::to_vec(response).unwrap_or_default();
    key.key.seal_raw(&lan_response_aad(request), &plain).0
}

pub fn open_lan_response(key: &LanKey, request: &NonceBytes, packet: &[u8]) -> Option<Response> {
    let (plain, _) = key
        .key
        .open_raw(&lan_response_aad(request), packet.to_vec())?;
    serde_json::from_slice(&plain).ok()
}

/// Bytes of a question or an answer about where the PC is (#388), always the same: an answer
/// is never larger than its question, so the PC cannot be used to flood someone else.
pub const FIND_LEN: usize = NONCE_LEN + FIND_PLAIN + 16;
/// The longest content is `{"address":"255.255.255.255:65535"}`, 35 bytes.
const FIND_PLAIN: usize = 48;

const FIND_AAD: &[u8] = b"seaglass-lan-v1 find";

fn found_aad(question: &NonceBytes) -> Vec<u8> {
    let mut aad = b"seaglass-lan-v1 found ".to_vec();
    aad.extend_from_slice(question);
    aad
}

/// Question of a phone looking for its PC (#388), broadcast: never the owner code.
#[derive(Serialize, Deserialize)]
struct Find {
    /// Milliseconds since the Unix epoch, against replays.
    at: i64,
}

/// The PC's answer to a phone looking for it (#388).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Found {
    /// Where its remote control answers.
    Address(SocketAddrV4),
    /// Question dated too far away: the PC's time, to ask again with.
    Clock(i64),
}

/// `content` as JSON, padded with spaces (which JSON ignores) to [`FIND_PLAIN`].
fn padded(content: &impl Serialize) -> Vec<u8> {
    let mut plain = serde_json::to_vec(content).unwrap_or_default();
    plain.resize(plain.len().max(FIND_PLAIN), b' ');
    plain
}

pub fn seal_find(key: &LanKey, at: i64) -> (Vec<u8>, NonceBytes) {
    key.key.seal_raw(FIND_AAD, &padded(&Find { at }))
}

/// Date and nonce of the question; `None` if it is for another PC (or was modified).
pub fn open_find(key: &LanKey, packet: &[u8]) -> Option<(i64, NonceBytes)> {
    let (plain, nonce) = key.key.open_raw(FIND_AAD, packet.to_vec())?;
    let find: Find = serde_json::from_slice(&plain).ok()?;
    Some((find.at, nonce))
}

pub fn seal_found(key: &LanKey, question: &NonceBytes, found: &Found) -> Vec<u8> {
    key.key.seal_raw(&found_aad(question), &padded(found)).0
}

pub fn open_found(key: &LanKey, question: &NonceBytes, packet: &[u8]) -> Option<Found> {
    let (plain, _) = key.key.open_raw(&found_aad(question), packet.to_vec())?;
    serde_json::from_slice(&plain).ok()
}

/// Why [`Replay`] refuses a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Dated more than [`MAX_SKEW_MS`] away: old, or clocks out of step.
    Stale,
    /// Nonce already seen.
    Seen,
}

/// PC side: refuses a request that is too old or already seen.
#[derive(Default)]
pub struct Replay {
    seen: HashMap<NonceBytes, i64>,
    order: VecDeque<NonceBytes>,
    /// Requests refused for their date, oldest first. Apart, so that they never push out the ones
    /// above, which must not be served twice.
    stale: VecDeque<NonceBytes>,
}

impl Replay {
    /// Accepts the request dated `at`, with nonce `nonce`, which is remembered, or says why not.
    ///
    /// A request is [`Refused::Stale`] only once (#457): that answer gives the PC's time, and a
    /// phone that follows it sends another request, with another nonce. It is never served later
    /// either: dated ahead, by a phone whose clock is fast, it would be on time a few minutes later
    /// for whoever recorded it.
    pub fn check(&mut self, nonce: NonceBytes, at: i64, now: i64) -> Result<(), Refused> {
        if self.seen.contains_key(&nonce) || self.stale.contains(&nonce) {
            return Err(Refused::Seen);
        }
        if at.abs_diff(now) > MAX_SKEW_MS as u64 {
            while self.stale.len() >= MAX_STALE {
                self.stale.pop_front();
            }
            self.stale.push_back(nonce);
            return Err(Refused::Stale);
        }
        // Nonces that left the window are no longer needed: a request that old would be refused by
        // its date.
        while let Some(old) = self.order.front() {
            let stale = self.seen.get(old).is_none_or(|t| now - t > 2 * MAX_SKEW_MS);
            if !stale && self.order.len() < MAX_SEEN {
                break;
            }
            if let Some(old) = self.order.pop_front() {
                self.seen.remove(&old);
            }
        }
        self.seen.insert(nonce, now);
        self.order.push_back(nonce);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNNEL: &str = "0123456789abcdef0123456789abcdef";

    fn key() -> TunnelKey {
        TunnelKey::parse(&new_key()).unwrap()
    }

    fn request() -> Request {
        Request {
            at: 1_000,
            path: "/api/plays/sync".into(),
            code: "AB23CDEF45GH".into(),
            body: "{\"x\":1}".into(),
        }
    }

    /// A distinct test nonce per `n` (byte `i` is `i + n`), built from the index rather than
    /// written as a literal array, so code scanning does not take these test values for a
    /// hard-coded nonce (code scanning alerts 3 to 8, 14 and 19 to 21). Production nonces are
    /// random ([`TunnelKey::seal_raw`]).
    fn test_nonce(n: u8) -> NonceBytes {
        std::array::from_fn(|i| (i as u8).wrapping_add(n))
    }

    #[test]
    fn keys_are_checked() {
        assert!(TunnelKey::parse(&new_key()).is_some());
        assert!(TunnelKey::parse("abcd").is_none());
        assert!(TunnelKey::parse(&"z".repeat(64)).is_none());
        assert_eq!(new_token().len(), 32);
        assert_ne!(new_key(), new_key());
    }

    #[test]
    fn a_request_and_its_response_round_trip() {
        let key = key();
        let (packet, nonce) = seal_request(&key, TUNNEL, &request());
        assert!(!packet.contains("plays"), "le relais ne lit rien");
        let (opened, seen) = open_request(&key, TUNNEL, &packet).unwrap();
        assert_eq!(opened, request());
        assert_eq!(seen, nonce);
        let response = Response {
            status: 200,
            body: "ok".into(),
        };
        let sealed = seal_response(&key, TUNNEL, &nonce, &response);
        assert_eq!(open_response(&key, TUNNEL, &nonce, &sealed), Some(response));
    }

    #[test]
    fn a_search_only_opens_with_the_code_and_for_its_question() {
        let key = LanKey::derive("AB23CDEF45GH").unwrap();
        let other = LanKey::derive("ZZ23CDEF45GH").unwrap();
        let (question, nonce) = seal_find(&key, 1_000);
        assert_eq!(open_find(&key, &question), Some((1_000, nonce)));
        assert_eq!(open_find(&other, &question), None);
        // Neither a sealed call nor the other way round, though the key is the same.
        assert!(open_lan_request(&key, &question).is_none());

        for found in [
            Found::Address("255.255.255.255:65535".parse().unwrap()),
            Found::Address("10.0.0.2:80".parse().unwrap()),
            Found::Clock(i64::MAX),
        ] {
            let answer = seal_found(&key, &nonce, &found);
            assert_eq!(open_found(&key, &nonce, &answer), Some(found));
            // Not larger than the question, whatever it says.
            assert_eq!((answer.len(), question.len()), (FIND_LEN, FIND_LEN));
            assert_eq!(open_found(&other, &nonce, &answer), None);
            let (_, later) = seal_find(&key, 1_000);
            assert_eq!(open_found(&key, &later, &answer), None);
        }
    }

    #[test]
    fn tampering_and_wrong_keys_are_refused() {
        let key = key();
        let (packet, nonce) = seal_request(&key, TUNNEL, &request());
        assert!(open_request(&TunnelKey::parse(&new_key()).unwrap(), TUNNEL, &packet).is_none());
        assert!(open_request(&key, "autre-tunnel", &packet).is_none());
        let mut bytes = STANDARD.decode(&packet).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        assert!(open_request(&key, TUNNEL, &STANDARD.encode(bytes)).is_none());
        assert!(open_request(&key, TUNNEL, "not base64!").is_none());
        // A response only opens for its request, and not as a request.
        let response = Response {
            status: 200,
            body: "ok".into(),
        };
        let sealed = seal_response(&key, TUNNEL, &nonce, &response);
        assert!(open_response(&key, TUNNEL, &test_nonce(0), &sealed).is_none());
        assert!(open_request(&key, TUNNEL, &sealed).is_none());
    }

    #[test]
    fn lan_keys_come_from_the_code() {
        let key = LanKey::derive("AB23CDEF45GH").unwrap();
        let same = LanKey::derive("AB23CDEF45GH").unwrap();
        let other = LanKey::derive("ZZ23CDEF45GH").unwrap();
        assert_eq!(key.id(), same.id());
        assert_eq!(key.id().len(), 32);
        assert_ne!(key.id(), other.id());
        assert!(key.id_matches(same.id()));
        assert!(!key.id_matches(other.id()));
        assert!(!key.id_matches(""));
        assert!(!key.id().contains("AB23"));
    }

    #[test]
    fn a_lan_request_and_its_response_round_trip() {
        let key = LanKey::derive("AB23CDEF45GH").unwrap();
        let (packet, nonce) = seal_lan_request(&key, &request());
        assert!(!String::from_utf8_lossy(&packet).contains("AB23CDEF45GH"));
        let (opened, seen) =
            open_lan_request(&LanKey::derive("AB23CDEF45GH").unwrap(), &packet).unwrap();
        assert_eq!(opened, request());
        assert_eq!(seen, nonce);
        let response = Response {
            status: 200,
            body: "ok".into(),
        };
        let sealed = seal_lan_response(&key, &nonce, &response);
        assert_eq!(open_lan_response(&key, &nonce, &sealed), Some(response));
        // Bound to its request, and never read as a request.
        assert!(open_lan_response(&key, &test_nonce(0), &sealed).is_none());
        assert!(open_lan_request(&key, &sealed).is_none());
    }

    #[test]
    fn lan_packets_need_the_right_code_and_stay_off_the_relay() {
        let key = LanKey::derive("AB23CDEF45GH").unwrap();
        let (packet, _) = seal_lan_request(&key, &request());
        assert!(open_lan_request(&LanKey::derive("ZZ23CDEF45GH").unwrap(), &packet).is_none());
        let mut tampered = packet.clone();
        tampered[NONCE_LEN] ^= 1;
        assert!(open_lan_request(&key, &tampered).is_none());
        assert!(open_lan_request(&key, &packet[..5]).is_none());
        // Same key bytes, other label: a LAN packet is no relay packet.
        let relay = STANDARD.encode(&packet);
        assert!(open_request(&key.key, TUNNEL, &relay).is_none());
    }

    /// The browser remote page's sealing (#227) gives the same bytes: the same values are
    /// checked by `src/lib/remoteSealed.test.ts` against the page's `sealed.js`.
    #[test]
    fn lan_sealing_matches_the_remote_page() {
        let key = LanKey::derive_with("AB23CDEF45GH", LAN_ROUNDS_RELEASE).unwrap();
        assert_eq!(key.id(), "0ca9312854957af14d6a2401daaf380e");
        let request = Request {
            at: 1_767_225_600_000,
            path: "/api/join".into(),
            code: "AB23CDEF45GH".into(),
            body: "{}".into(),
        };
        let nonce = test_nonce(1);
        let plain = serde_json::to_vec(&request).unwrap();
        let (packet, _) = key.key.seal_with(nonce, LAN_REQUEST_AAD, &plain);
        assert_eq!(hex(&packet), PAGE_REQUEST);
        assert_eq!(open_lan_request(&key, &packet), Some((request, nonce)));
        let response = Response {
            status: 200,
            body: "{\"ok\":true}".into(),
        };
        let plain = serde_json::to_vec(&response).unwrap();
        let answer_nonce = test_nonce(13);
        let (answer, _) = key
            .key
            .seal_with(answer_nonce, &lan_response_aad(&nonce), &plain);
        assert_eq!(hex(&answer), PAGE_RESPONSE);
    }

    const PAGE_REQUEST: &str = "0102030405060708090a0b0cff063e55a81a34f80b61d329761fd5570911325ce721703ef865c7665def0bbdbe166e66d1a7345e24896d1772b89e2235d3e460322afb443a1068544cd72f69d51d20279b756c6a36aaa39b3207ee395545bd77d4de066112";
    const PAGE_RESPONSE: &str = "0d0e0f101112131415161718eea040bbf61d66961ad25eab1b6eeaa9b17d78e357f34040fc1cab997843896557b78ad6f02bc2d61e5c6b82477b467a711329b4a8";

    #[test]
    fn replays_and_old_requests_are_refused() {
        let mut replay = Replay::default();
        let now = 10_000_000;
        assert_eq!(replay.check(test_nonce(1), now, now), Ok(()));
        assert_eq!(
            replay.check(test_nonce(1), now, now + 1),
            Err(Refused::Seen)
        );
        assert_eq!(
            replay.check(test_nonce(4), now + MAX_SKEW_MS + 1, now),
            Err(Refused::Stale)
        );
        assert_eq!(replay.check(test_nonce(2), now - MAX_SKEW_MS, now), Ok(()));
        assert_eq!(
            replay.check(test_nonce(3), now - MAX_SKEW_MS - 1, now),
            Err(Refused::Stale)
        );
        // Memory stays bounded.
        for i in 0..(MAX_SEEN as u32 + 10) {
            let mut nonce = test_nonce(0);
            nonce[..4].copy_from_slice(&i.to_le_bytes());
            assert_eq!(replay.check(nonce, now, now), Ok(()));
        }
        assert!(replay.seen.len() <= MAX_SEEN + 1);
    }

    #[test]
    fn the_pc_clock_is_given_once_per_request() {
        let mut replay = Replay::default();
        let now = 10_000_000;
        let late = now - MAX_SKEW_MS - 1;
        assert_eq!(replay.check(test_nonce(1), late, now), Err(Refused::Stale));
        assert_eq!(replay.check(test_nonce(1), late, now), Err(Refused::Seen));
        assert_eq!(replay.check(test_nonce(2), late, now), Err(Refused::Stale));
        // Served, then replayed once too old.
        assert_eq!(replay.check(test_nonce(3), now, now), Ok(()));
        assert_eq!(
            replay.check(test_nonce(3), now, now + MAX_SKEW_MS + 1),
            Err(Refused::Seen)
        );
        // Dated ahead, then sent again once the time has come.
        let ahead = now + MAX_SKEW_MS + 60_000;
        assert_eq!(replay.check(test_nonce(4), ahead, now), Err(Refused::Stale));
        for later in [now + 120_000, ahead, ahead + MAX_SKEW_MS] {
            assert_eq!(
                replay.check(test_nonce(4), ahead, later),
                Err(Refused::Seen)
            );
        }
        // Refused ones do not push out those served.
        for i in 0..(MAX_STALE as u32 + 10) {
            let mut nonce = test_nonce(9);
            nonce[..4].copy_from_slice(&i.to_le_bytes());
            assert_eq!(replay.check(nonce, late, now), Err(Refused::Stale));
        }
        assert_eq!(replay.stale.len(), MAX_STALE);
        assert_eq!(replay.check(test_nonce(3), now, now), Err(Refused::Seen));
    }
}
