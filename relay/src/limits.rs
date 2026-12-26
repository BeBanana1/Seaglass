//! Per-address limits (GCRA) and comparison helpers.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

use rand::RngCore;

/// `max` events per address over `window` in the long run, as a GCRA (#270): up to `max` at
/// once, then one every `window / max`, so a single window can see up to `2 * max - 1`. One
/// `Instant` per address whatever `max` is: the sliding window before it kept every event,
/// up to 240 MiB for 50 000 addresses at 300 a minute in a container of 128 MiB.
pub struct Rate {
    /// No event at all (`max` of 0).
    closed: bool,
    /// Time one event takes back from the burst.
    interval: Duration,
    /// How far ahead of now an address's next theoretical event may be: the burst.
    tolerance: Duration,
    /// Theoretical time of each address's next event. Past it, the address has its whole
    /// burst back and its entry is the same as none: `prune` drops it.
    next: HashMap<IpAddr, Instant>,
    /// Last prune made by `allow` on a full table.
    pruned: Option<Instant>,
}

/// Most addresses tracked: beyond that, a new address is refused, unless a prune (at most
/// once per `PRUNE_PAUSE`, or the sweep) frees room.
const MAX_ADDRESSES: usize = 50_000;
const PRUNE_PAUSE: Duration = Duration::from_secs(1);

impl Rate {
    pub fn new(max: usize, window: Duration) -> Self {
        let interval =
            (window / u32::try_from(max.max(1)).unwrap_or(u32::MAX)).max(Duration::from_nanos(1));
        Self {
            closed: max == 0,
            interval,
            tolerance: window.saturating_sub(interval),
            next: HashMap::new(),
            pruned: None,
        }
    }

    /// True if the event is allowed; it is then counted.
    pub fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        if self.closed {
            return false;
        }
        if !self.next.contains_key(&ip) && self.next.len() >= MAX_ADDRESSES {
            if self
                .pruned
                .is_none_or(|at| now.duration_since(at) >= PRUNE_PAUSE)
            {
                self.pruned = Some(now);
                self.prune(now);
            }
            if self.next.len() >= MAX_ADDRESSES {
                return false;
            }
        }
        let next = self.next.get(&ip).map_or(now, |at| (*at).max(now));
        if next.duration_since(now) > self.tolerance {
            return false;
        }
        self.next.insert(ip, next + self.interval);
        true
    }

    /// Forgets the addresses that have their whole burst back.
    pub fn prune(&mut self, now: Instant) {
        self.next.retain(|_, at| *at > now);
    }
}

/// The address every limit counts: an IPv4 as is (also when seen as `::ffff:a.b.c.d`), an
/// IPv6 reduced to its /64 prefix. A provider gives each customer at least a /64: counted
/// one by one, its addresses would let a single client slip past every per-address limit,
/// or fill the tables, which then refuse every new address.
pub fn network(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & (u128::MAX << 64))),
        },
    }
}

/// 128 random bits in hexadecimal.
pub fn random_token() -> String {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().fold(String::with_capacity(32), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Constant-time comparison (host key, resume secret). `black_box`: the optimizer must not
/// see that the result is known at the first difference.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| std::hint::black_box(acc | (x ^ y)))
            == 0
}

/// Code typed by a guest: case, spaces and dashes ignored (like the app).
pub fn code_matches(expected: &str, given: &str) -> bool {
    let given: String = given
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    !expected.is_empty() && same(expected, &given)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));

    #[test]
    fn rate_allows_a_burst_then_a_steady_pace() {
        let s = Duration::from_secs;
        let mut rate = Rate::new(2, s(60));
        let t0 = Instant::now();
        assert!(rate.allow(IP, t0));
        assert!(rate.allow(IP, t0));
        // One event back every 30 s.
        assert!(!rate.allow(IP, t0 + s(29)));
        assert!(rate.allow(IP, t0 + s(30)));
        assert!(!rate.allow(IP, t0 + s(31)));
        // Whole burst back at t0 + 90 s: only then is the entry dropped.
        rate.prune(t0 + s(89));
        assert_eq!(rate.next.len(), 1);
        rate.prune(t0 + s(90));
        assert!(rate.next.is_empty());
        assert!(!Rate::new(0, s(60)).allow(IP, t0));
    }

    #[test]
    fn a_full_table_is_pruned_at_most_once_a_second() {
        let s = Duration::from_secs;
        let mut rate = Rate::new(1, s(60));
        let t0 = Instant::now();
        for i in 0..MAX_ADDRESSES {
            let ip = IpAddr::V4(Ipv4Addr::from(0x0b00_0000 + u32::try_from(i).unwrap()));
            assert!(rate.allow(ip, t0));
        }
        assert!(!rate.allow(IP, t0));
        // The entries are free at t0 + 60 s, but the last prune was less than 1 s ago.
        rate.pruned = Some(t0 + s(60) - Duration::from_millis(500));
        assert!(!rate.allow(IP, t0 + s(60)));
        assert!(rate.allow(IP, t0 + s(61)));
        assert_eq!(rate.next.len(), 1);
    }

    #[test]
    fn an_ipv6_network_counts_as_one_address() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let prefix = ip("2001:db8:1:2::");
        assert_eq!(network(ip("2001:db8:1:2:aaaa:bbbb:cccc:dddd")), prefix);
        assert_eq!(network(ip("2001:db8:1:2::1")), prefix);
        assert_ne!(network(ip("2001:db8:1:3::1")), prefix);
        assert_eq!(network(ip("::ffff:192.0.2.7")), ip("192.0.2.7"));
        assert_eq!(network(IP), IP);

        let mut rate = Rate::new(2, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(rate.allow(network(ip("2001:db8:1:2::1")), t0));
        assert!(rate.allow(network(ip("2001:db8:1:2::2")), t0));
        assert!(!rate.allow(network(ip("2001:db8:1:2::3")), t0));
    }

    #[test]
    fn codes_and_secrets() {
        assert!(code_matches("AB23CD", "ab2-3 cd"));
        assert!(!code_matches("AB23CD", "AB23CE"));
        assert!(!code_matches("", ""));
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "bbc"));
        assert!(!same("abc", "abcd"));
        assert!(same("", ""));
        assert_eq!(random_token().len(), 32);
    }
}
