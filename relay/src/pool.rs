//! What the relay has only so much of (memory, slots), shared between addresses.
//!
//! A limit for the whole relay alone is a way to shut everybody out: whoever takes it all. So each
//! of these has a share per address as well, and what is taken is given back with the memory it
//! stands for, never earlier: `Taken` travels with the buffer, in a queue or in an answer.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use axum::body::Bytes;

/// Limits of a `Pool`, in the unit of its callers (bytes, slots).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    pub total: usize,
    pub per_address: usize,
}

#[derive(Default)]
struct Used {
    total: usize,
    addresses: HashMap<IpAddr, usize>,
}

#[derive(Default)]
pub struct Pool(Mutex<Used>);

impl Pool {
    fn lock(&self) -> std::sync::MutexGuard<'_, Used> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// True if `amount` would be given to `ip` now. Takes nothing.
    pub fn fits(&self, ip: IpAddr, amount: usize, caps: Caps) -> bool {
        self.lock().fits(ip, amount, caps)
    }

    /// A share of `ip`, empty: `Taken::grow` fills it.
    pub fn share(self: &Arc<Self>, ip: IpAddr, caps: Caps) -> Taken {
        Taken {
            pool: Arc::clone(self),
            ip,
            caps,
            amount: 0,
        }
    }

    /// `amount` for `ip`, or nothing at all.
    pub fn take(self: &Arc<Self>, ip: IpAddr, amount: usize, caps: Caps) -> Option<Taken> {
        let mut taken = self.share(ip, caps);
        taken.grow(amount).then_some(taken)
    }

    #[cfg(test)]
    pub fn used(&self) -> usize {
        self.lock().total
    }
}

impl Used {
    fn fits(&self, ip: IpAddr, amount: usize, caps: Caps) -> bool {
        let own = self.addresses.get(&ip).copied().unwrap_or(0);
        amount <= caps.total.saturating_sub(self.total)
            && amount <= caps.per_address.saturating_sub(own)
    }
}

/// Part of a `Pool`, given back when dropped.
pub struct Taken {
    pool: Arc<Pool>,
    ip: IpAddr,
    caps: Caps,
    amount: usize,
}

impl Taken {
    /// Takes `more`; `false`, and nothing taken, past a limit.
    pub fn grow(&mut self, more: usize) -> bool {
        let mut used = self.pool.lock();
        if !used.fits(self.ip, more, self.caps) {
            return false;
        }
        if more > 0 {
            used.total += more;
            *used.addresses.entry(self.ip).or_default() += more;
            self.amount += more;
        }
        true
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        if self.amount == 0 {
            return;
        }
        let mut used = self.pool.lock();
        used.total = used.total.saturating_sub(self.amount);
        if let Some(own) = used.addresses.get_mut(&self.ip) {
            *own = own.saturating_sub(self.amount);
            if *own == 0 {
                used.addresses.remove(&self.ip);
            }
        }
    }
}

/// `data` as the body of an answer, with what it holds (`Taken`, a permit): given back once the
/// HTTP server has written it all, or given up on it, not when the handler returns.
pub fn bytes_holding<D, H>(data: D, held: H) -> Bytes
where
    D: AsRef<[u8]> + Send + 'static,
    H: Send + 'static,
{
    struct Holding<D, H> {
        data: D,
        _held: H,
    }
    impl<D: AsRef<[u8]>, H> AsRef<[u8]> for Holding<D, H> {
        fn as_ref(&self) -> &[u8] {
            self.data.as_ref()
        }
    }
    Bytes::from_owner(Holding { data, _held: held })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: Caps = Caps {
        total: 10,
        per_address: 6,
    };

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, last])
    }

    #[test]
    fn one_address_never_takes_it_all() {
        let pool = Arc::new(Pool::default());
        let mut first = pool.take(ip(1), 4, CAPS).unwrap();
        assert!(!first.grow(3));
        assert!(first.grow(2));
        assert!(pool.take(ip(1), 1, CAPS).is_none());
        // Another address gets the rest, up to the total.
        assert!(pool.take(ip(2), 5, CAPS).is_none());
        let second = pool.take(ip(2), 4, CAPS).unwrap();
        assert!(pool.take(ip(3), 1, CAPS).is_none());
        drop(first);
        assert!(pool.fits(ip(1), 6, CAPS));
        drop(second);
        assert_eq!(pool.used(), 0);
        assert!(pool.lock().addresses.is_empty());
    }

    #[test]
    fn a_body_gives_its_share_back_with_its_last_copy() {
        let pool = Arc::new(Pool::default());
        let taken = pool.take(ip(1), 3, CAPS).unwrap();
        let bytes = bytes_holding("abc".to_owned(), taken);
        let end = bytes.slice(2..);
        drop(bytes);
        assert_eq!(pool.used(), 3);
        assert_eq!(&end[..], b"c");
        drop(end);
        assert_eq!(pool.used(), 0);
    }
}
