//! Answers a linked phone that lost this PC (#388): the router gave it another address, and
//! the phone broadcasts a question on the local network (`handoff/find.rs`).
//!
//! The question is sealed with the key derived from the owner code, and so is the answer: the
//! PC stays silent for anyone else, and announces itself to nobody. It answers with its own
//! address on the way to the phone, and the port its remote control is served on.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;

use super::api::Owner;
use super::{PORT, ip_towards};
use crate::handoff::find::is_home;
use crate::handoff::sealed::FIND_LEN;

/// The port is taken (another copy of the app): tried again from time to time.
const BIND_RETRY: Duration = Duration::from_secs(30);
/// Questions looked at per second, all senders together: a search sends 6.
const MAX_PER_SECOND: u32 = 50;
/// Of these, from one address (#535): a noisy device does not use up the others' share.
const MAX_PER_ADDRESS: u32 = 10;

/// Answers until the task is cancelled, with the remote control served on `port`.
pub(super) async fn run(owner: &Owner, port: u16) {
    let mut told = false;
    loop {
        match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT)).await {
            Ok(socket) => serve(&socket, owner, port).await,
            Err(e) if !told => {
                told = true;
                tracing::info!("Remote control: linked phones cannot look for this computer ({e})");
            }
            Err(_) => {}
        }
        tokio::time::sleep(BIND_RETRY).await;
    }
}

/// Never returns: an error on one packet says nothing about the next one (Windows reports
/// there that the previous answer found nobody).
pub(super) async fn serve(socket: &UdpSocket, owner: &Owner, port: u16) {
    let mut buf = [0u8; 1500];
    let mut budget = Budget::new(Instant::now());
    loop {
        let (len, from) = match socket.recv_from(&mut buf).await {
            Ok((len, SocketAddr::V4(from))) => (len, from),
            Ok(_) => continue,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(20)).await;
                continue;
            }
        };
        if len != FIND_LEN || !is_home(*from.ip()) || !budget.take(*from.ip(), Instant::now()) {
            continue;
        }
        let Some(ip) = ip_towards(*from.ip()) else {
            continue;
        };
        if let Some(answer) = owner.find(&buf[..len], SocketAddrV4::new(ip, port)).await
            && let Err(e) = socket.send_to(&answer, from).await
        {
            tracing::debug!("Remote control: answer to a phone's search not sent ({e})");
        }
    }
}

/// At most [`MAX_PER_SECOND`] packets per second, [`MAX_PER_ADDRESS`] of them per address.
struct Budget {
    since: Instant,
    used: u32,
    /// Only the packets let through are counted, so never more than `MAX_PER_SECOND` addresses.
    by_address: HashMap<Ipv4Addr, u32>,
}

impl Budget {
    fn new(now: Instant) -> Self {
        Self {
            since: now,
            used: 0,
            by_address: HashMap::new(),
        }
    }

    fn take(&mut self, from: Ipv4Addr, now: Instant) -> bool {
        if now.duration_since(self.since) >= Duration::from_secs(1) {
            *self = Self::new(now);
        }
        let sent = self.by_address.get(&from).copied().unwrap_or(0);
        if self.used >= MAX_PER_SECOND || sent >= MAX_PER_ADDRESS {
            return false;
        }
        self.used += 1;
        self.by_address.insert(from, sent + 1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_is_cut_then_forgotten() {
        let start = Instant::now();
        let mut budget = Budget::new(start);
        let address = |n: u32| Ipv4Addr::new(192, 168, 1, n as u8);
        // One device only uses its own share, even if it goes on.
        assert!((0..MAX_PER_ADDRESS).all(|_| budget.take(address(1), start)));
        assert!((0..MAX_PER_SECOND).all(|_| !budget.take(address(1), start)));
        let others = MAX_PER_SECOND - MAX_PER_ADDRESS;
        assert!((0..others).all(|n| budget.take(address(2 + n), start)));
        assert!(!budget.take(address(200), start));
        assert_eq!(budget.by_address.len(), others as usize + 1);
        assert!(budget.take(address(1), start + Duration::from_secs(1)));
    }
}
