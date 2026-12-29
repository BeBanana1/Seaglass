//! Finding the linked PC again when the router gave it another address (#388), phone side.
//!
//! A call that reaches nobody at the known address, or not the PC, broadcasts a question on the
//! local network, sealed with the key derived from the owner code (`sealed::seal_find`, without
//! the code itself). Only the linked PC can open it (`jam/remote/finder.rs`); its address is
//! read inside the sealed answer, never taken from the sender of the packet.
//!
//! The link only moves once that address has answered a **sealed** call: plain HTTP is never
//! tried there, whatever the link knew before, and the sealed-calls pin (#226) moves with it.
//! Every copy of the link then follows ([`Link::here`]), and the credential store is updated.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::time::Instant;

use super::sealed::{self, FIND_LEN, Found, LanKey};
use super::transport::PREFER_RELAY;
use super::{LanPin, Link, credentials, history, lan, local_network};

/// The question goes out several times: nothing makes a broadcast reach everyone on Wi-Fi.
const ASK_AT: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(250),
    Duration::from_millis(600),
];
/// Answers came within 11 ms on a Galaxy S21 (#388).
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1_200);
/// A search that found nothing is not made again before this.
const PAUSE: Duration = Duration::from_secs(10);

/// Address and owner code of a link.
type Known = (String, String);

/// Where the PCs found again are now.
static MOVED: LazyLock<Mutex<HashMap<Known, String>>> = LazyLock::new(Mutex::default);

/// One search at a time.
static SEARCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The links whose PC was searched for in vain, and when.
static IN_VAIN: LazyLock<Mutex<HashMap<Known, Instant>>> = LazyLock::new(Mutex::default);

/// Address of a home network (RFC 1918): what a router gives, and changes. Neither public nor a
/// VPN of the Tailscale kind (100.64/10), where a link must not leave an address that also
/// works away from home. Loopback in tests only.
pub(crate) fn is_home(ip: Ipv4Addr) -> bool {
    ip.is_private() || (cfg!(test) && ip.is_loopback())
}

/// "Unlink": nothing is followed anymore, and the next link may search right away.
pub(super) fn forget_all() {
    if let Ok(mut moved) = MOVED.lock() {
        moved.clear();
    }
    if let Ok(mut in_vain) = IN_VAIN.lock() {
        in_vain.clear();
    }
}

/// `from` is now at `to`, and so is whatever had moved to `from`.
fn follow(moved: &mut HashMap<Known, String>, from: Known, to: &str) {
    for ((_, code), base) in moved.iter_mut() {
        if *code == from.1 && *base == from.0 {
            to.clone_into(base);
        }
    }
    moved.insert(from, to.to_owned());
    // Back where it was.
    moved.retain(|(base, _), to| base != to);
}

impl Link {
    fn known(&self) -> Known {
        (self.base.clone(), self.code.clone())
    }

    /// This link, at the address where its PC was last found.
    pub fn here(&self) -> Self {
        let moved = MOVED
            .lock()
            .ok()
            .and_then(|m| m.get(&self.known()).cloned());
        match moved {
            Some(base) => self.at(base),
            None => self.clone(),
        }
    }

    /// Same PC at `base`, where it answered a sealed call: pinned to them.
    fn at(&self, base: String) -> Self {
        Self {
            base,
            lan: LanPin {
                sealed: true,
                ..self.lan
            },
            ..self.clone()
        }
    }

    /// The address given by the user is the one to try, whatever was found before, or not: the
    /// PC may have just been started.
    pub(super) fn forget_search(&self) {
        if let Ok(mut moved) = MOVED.lock() {
            moved.remove(&self.known());
        }
        if let Ok(mut in_vain) = IN_VAIN.lock() {
            in_vain.remove(&self.known());
        }
    }

    /// Whether this PC was searched for in vain less than [`PAUSE`] ago.
    fn just_searched(&self) -> bool {
        IN_VAIN.lock().is_ok_and(|in_vain| {
            in_vain
                .get(&self.known())
                .is_some_and(|at| at.elapsed() < PAUSE)
        })
    }

    /// Looks for the PC on the local network after a call that did not reach it: the link at its
    /// new address, checked and kept. `None` if it was not found, or not elsewhere. Asks for no
    /// permission: the calls made by the user do (`local_network::ask`).
    pub(crate) async fn find(&self) -> Option<Self> {
        let targets = self.search_targets();
        if targets.is_empty() {
            return None;
        }
        if local_network::missing().await {
            tracing::debug!("Handoff: computer not searched for, no access to the local network");
            return None;
        }
        let _alone = SEARCHING.lock().await;
        // Found by another call while this one was waiting.
        let here = self.here();
        if here.base != self.base {
            return Some(here);
        }
        if self.just_searched() {
            tracing::debug!("Handoff: computer not searched for again, just done in vain");
            return None;
        }
        let Some(found) = self.search(&targets).await else {
            if let Ok(mut in_vain) = IN_VAIN.lock() {
                in_vain.insert(self.known(), Instant::now());
            }
            return None;
        };
        if let Ok(mut moved) = MOVED.lock() {
            follow(&mut moved, self.known(), &found.base);
        }
        // The relay was only preferred because the old address did not answer.
        PREFER_RELAY.store(false, Ordering::Relaxed);
        tracing::info!("Handoff: the computer changed address, link moved");
        if found.lan.stored
            && let Err(e) = credentials::follow(&found).await
        {
            // Found again at the next launch.
            tracing::warn!("Handoff: could not keep the computer's new address ({e})");
        }
        Some(found)
    }

    async fn search(&self, targets: &[SocketAddrV4]) -> Option<Self> {
        let key = lan::lan_key(&self.code).await?;
        let mut answer = ask(&key, self.pc_now_ms(), targets).await?;
        if let Found::Clock(pc) = answer {
            self.set_clock_offset(pc.saturating_sub(history::now_ms()));
            answer = ask(&key, self.pc_now_ms(), targets).await?;
        }
        let Found::Address(address) = answer else {
            return None;
        };
        if !is_home(*address.ip()) {
            tracing::warn!("Handoff: the computer gave an address off the local network, ignored");
            return None;
        }
        // Written like any link's address, to compare with it.
        let base = Self::parse(&format!("http://{address}/#{}", self.code))?.base;
        if base == self.base {
            tracing::info!(
                "Handoff: the computer is on the network at its known address, but does not answer calls there (firewall?)"
            );
            return None;
        }
        let found = self.at(base);
        found.copy_clock(self);
        match found.post_sealed("api/join", None).await {
            Ok((200, _)) => {
                found.set_sealed();
                Some(found)
            }
            Ok((status, _)) => {
                tracing::info!("Handoff: the computer's new address refused the check ({status})");
                None
            }
            Err(_) => {
                tracing::info!("Handoff: the computer's new address does not answer sealed calls");
                None
            }
        }
    }

    /// Where to ask: the whole network, and the known address's own one in case a VPN on the
    /// phone takes the first. Nothing for a link that is not on a home network.
    #[cfg(not(test))]
    fn search_targets(&self) -> Vec<SocketAddrV4> {
        self.home_ip().map_or_else(Vec::new, |ip| {
            let [a, b, c, _] = ip.octets();
            [Ipv4Addr::BROADCAST, Ipv4Addr::new(a, b, c, 255)]
                .map(|ip| SocketAddrV4::new(ip, crate::jam::remote::PORT))
                .to_vec()
        })
    }

    /// Tests never broadcast: only the finder given for this address is asked.
    #[cfg(test)]
    fn search_targets(&self) -> Vec<SocketAddrV4> {
        let finders = tests::FINDERS.lock().unwrap();
        self.home_ip()
            .and_then(|_| finders.get(&self.base).copied())
            .into_iter()
            .collect()
    }

    fn home_ip(&self) -> Option<Ipv4Addr> {
        let url = reqwest::Url::parse(&self.base).ok()?;
        url.host_str()?.parse().ok().filter(|ip| is_home(*ip))
    }

    /// Tests: a search for this link's PC asks `finder`.
    #[cfg(test)]
    pub(crate) fn search_at(&self, finder: SocketAddrV4) {
        tests::FINDERS
            .lock()
            .unwrap()
            .insert(self.base.clone(), finder);
    }

    /// Tests: the system just gave `addr` to one of them. What the process keeps of that address
    /// comes from another test, which had it before (#452).
    #[cfg(test)]
    pub(crate) fn new_address(addr: std::net::SocketAddr) {
        let known = format!("http://{addr}/");
        Self::forget_peer(&known);
        MOVED
            .lock()
            .unwrap()
            .retain(|(base, _), to| *base != known && *to != known);
        IN_VAIN
            .lock()
            .unwrap()
            .retain(|(base, _), _| *base != known);
        tests::FINDERS.lock().unwrap().remove(&known);
    }
}

/// Asks `targets` where the PC is, and waits for the first answer that opens.
async fn ask(key: &LanKey, now_ms: i64, targets: &[SocketAddrV4]) -> Option<Found> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.ok()?;
    socket.set_broadcast(true).ok()?;
    let start = Instant::now();
    let mut nonces = Vec::with_capacity(ASK_AT.len());
    let mut buf = [0u8; 1500];
    loop {
        // The same packet to every target: the PC answers it once.
        while let Some(at) = ASK_AT.get(nonces.len())
            && start.elapsed() >= *at
        {
            let (packet, nonce) = sealed::seal_find(key, now_ms);
            nonces.push(nonce);
            for target in targets {
                if let Err(e) = socket.send_to(&packet, target).await {
                    tracing::debug!("Handoff: search not sent ({e})");
                }
            }
        }
        let until = start + ASK_AT.get(nonces.len()).copied().unwrap_or(ANSWER_TIMEOUT);
        match tokio::time::timeout_at(until, socket.recv_from(&mut buf)).await {
            Ok(Ok((FIND_LEN, _))) => {
                let found = nonces
                    .iter()
                    .find_map(|nonce| sealed::open_found(key, nonce, &buf[..FIND_LEN]));
                if found.is_some() {
                    return found;
                }
            }
            Ok(Ok(_)) => {}
            // Windows reports there that nobody listens at a target.
            Ok(Err(_)) => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(_) => {}
        }
        if start.elapsed() >= ANSWER_TIMEOUT {
            tracing::info!("Handoff: the computer was not found on the local network");
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) static FINDERS: LazyLock<Mutex<HashMap<String, SocketAddrV4>>> =
        LazyLock::new(Mutex::default);

    const A: &str = "http://192.168.1.20:47801/";
    const B: &str = "http://192.168.1.31:47801/";
    const C: &str = "http://192.168.1.42:47801/";

    fn at(base: &str) -> Known {
        (base.to_owned(), "AB23CDEF45GH".to_owned())
    }

    #[test]
    fn copies_of_the_link_follow_every_move() {
        let mut moved = HashMap::new();
        follow(&mut moved, at(A), B);
        assert_eq!(moved.get(&at(A)).map(String::as_str), Some(B));
        // A copy still at A goes straight to C, not to B.
        follow(&mut moved, at(B), C);
        assert_eq!(moved.get(&at(A)).map(String::as_str), Some(C));
        assert_eq!(moved.get(&at(B)).map(String::as_str), Some(C));
        // Back to A: a copy at A is right again.
        follow(&mut moved, at(C), A);
        assert_eq!(moved.get(&at(A)), None);
        assert_eq!(moved.get(&at(B)).map(String::as_str), Some(A));
        // Another PC linked at one of these addresses is not concerned.
        assert_eq!(moved.get(&(B.to_owned(), "ZZ23CDEF45GH".to_owned())), None);
    }

    #[test]
    fn only_home_addresses_are_followed() {
        let home = |base: &str| {
            Link::parse(&format!("{base}#AB23CDEF45GH"))
                .unwrap()
                .home_ip()
        };
        assert!(home(A).is_some());
        assert!(home("http://10.0.0.5:47801/").is_some());
        assert!(home("http://172.16.3.4/").is_some());
        for elsewhere in [
            "http://100.101.102.103:47801/",
            "http://203.0.113.7:47801/",
            "http://pc.local:47801/",
            "http://[fd00::1]:47801/",
        ] {
            assert_eq!(home(elsewhere), None, "{elsewhere}");
        }
    }
}
