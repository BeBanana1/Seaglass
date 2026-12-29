//! Device tunnels (gitea#430): a user's computer stays reachable by its paired phone outside
//! the local network, for playback handoff and listening history.
//!
//! Unlike a Jam, the relay creates and keeps nothing: the PC draws its own identifier and
//! secret, and the tunnel only exists while it is connected. The relay only forwards
//! end-to-end encrypted packets (key known to both devices only): it reads nothing of them.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, Semaphore, SemaphorePermit, mpsc, oneshot};

use crate::DEVICE_MAX_UPLOAD_KIB;
use crate::jams::{ForwardError, Reply};
use crate::limits::same;
use crate::protocol::ToDevice;

/// Longest wait for the PC's answer (a history batch is about 1 MB): `Config::device_timeout`.
pub const DEVICE_TIMEOUT: Duration = Duration::from_secs(30);
const QUEUE: usize = 16;
const MAX_PENDING: usize = 16;

/// Valid identifier or secret: 32 to 64 hexadecimal characters.
pub fn is_token(s: &str) -> bool {
    (32..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachError {
    /// Identifier already connected with another secret.
    Taken,
    /// The relay already has all its tunnels.
    Full,
    /// This address already has all of its own.
    TooManyForAddress,
}

struct Inner {
    host: mpsc::Sender<ToDevice>,
    generation: u64,
    pending: HashMap<u64, oneshot::Sender<Reply>>,
    next_rid: u64,
}

pub struct Device {
    secret: String,
    ip: IpAddr,
    inner: Mutex<Inner>,
    /// Upload budget reserved by this device, in KiB.
    upload_budget: Semaphore,
    /// Notified when the last pending request finishes, times out, or is cancelled.
    cleared: Notify,
    /// A new connection of the same PC took the place: the old one closes.
    pub replaced: Notify,
}

impl Device {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reserves upload memory against this device's share so a single tunnel cannot exhaust
    /// the relay's global upload pool.
    pub fn try_reserve(&self, kib: u32) -> Result<SemaphorePermit<'_>, ForwardError> {
        self.upload_budget
            .try_acquire_many(kib)
            .map_err(|_| ForwardError::Busy)
    }

    pub fn waiters_cleared(&self) -> &Notify {
        &self.cleared
    }

    /// True while a request from the phone awaits the PC's answer: the only time the relay
    /// reads the PC's connection (`device::run`). `forward` registers the request before
    /// handing it to the connection, which therefore sees it on its next turn.
    pub fn awaits_answer(&self) -> bool {
        !self.lock().pending.is_empty()
    }

    /// Forgets the requests of `rids` that nobody waits for anymore.
    pub fn keep_awaited(&self, rids: &mut Vec<u64>) {
        let inner = self.lock();
        rids.retain(|rid| inner.pending.contains_key(rid));
    }

    /// The requests other than `rids` fail right away: the PC will not get them.
    pub fn fail_others(&self, rids: &[u64]) {
        self.lock().pending.retain(|rid, _| rids.contains(rid));
    }

    /// Forwards a packet from the phone to the PC and waits for its answer, `timeout` in all:
    /// the wait for room in the queue of a PC that reads slowly counts too.
    pub async fn forward(
        &self,
        client: IpAddr,
        body: String,
        timeout: Duration,
    ) -> Result<Reply, ForwardError> {
        let deadline = tokio::time::Instant::now() + timeout;
        let (host, rid, rx) = {
            let mut inner = self.lock();
            if inner.pending.len() >= MAX_PENDING {
                return Err(ForwardError::Busy);
            }
            inner.next_rid += 1;
            let rid = inner.next_rid;
            let (tx, rx) = oneshot::channel();
            inner.pending.insert(rid, tx);
            (inner.host.clone(), rid, rx)
        };
        struct PendingGuard<'a> {
            device: &'a Device,
            rid: u64,
        }
        impl Drop for PendingGuard<'_> {
            fn drop(&mut self) {
                let mut inner = self.device.lock();
                if inner.pending.remove(&self.rid).is_some() && inner.pending.is_empty() {
                    self.device.cleared.notify_waiters();
                }
            }
        }
        let _guard = PendingGuard { device: self, rid };
        let request = ToDevice::Request {
            rid,
            client: client.to_string(),
            body,
        };
        match tokio::time::timeout_at(deadline, host.send(request)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return Err(ForwardError::Offline),
            Err(_) => return Err(ForwardError::Busy),
        }
        match tokio::time::timeout_at(deadline, rx).await {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(_)) => Err(ForwardError::Offline),
            Err(_) => Err(ForwardError::Busy),
        }
    }

    pub fn respond(&self, rid: u64, reply: Reply) {
        let mut inner = self.lock();
        let tx = inner.pending.remove(&rid);
        let empty = inner.pending.is_empty();
        drop(inner);
        if empty {
            self.cleared.notify_waiters();
        }
        if let Some(tx) = tx {
            let _ = tx.send(reply);
        }
    }
}

#[derive(Default)]
pub struct Devices {
    devices: Mutex<HashMap<String, Arc<Device>>>,
    next_generation: Mutex<u64>,
}

impl Devices {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Device>>> {
        self.devices.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, id: &str) -> Option<Arc<Device>> {
        self.lock().get(id).cloned()
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Attaches a PC's connection: returns the queue of its messages and its number. A
    /// connection of the same PC still attached (same secret) is replaced: it often comes
    /// back before the relay has seen the old one die. The per-address limit also counts a PC
    /// coming back from another address.
    pub fn attach(
        &self,
        id: &str,
        secret: &str,
        ip: IpAddr,
        max: usize,
        max_per_address: usize,
    ) -> Result<(Arc<Device>, mpsc::Receiver<ToDevice>, u64), AttachError> {
        let generation = {
            let mut next = self
                .next_generation
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *next += 1;
            *next
        };
        let mut devices = self.lock();
        let previous = match devices.get(id) {
            Some(device) if !same(&device.secret, secret) => return Err(AttachError::Taken),
            previous => previous.cloned(),
        };
        if previous.is_none() && devices.len() >= max {
            return Err(AttachError::Full);
        }
        if previous.as_ref().is_none_or(|p| p.ip != ip)
            && devices.values().filter(|d| d.ip == ip).count() >= max_per_address
        {
            return Err(AttachError::TooManyForAddress);
        }
        let (tx, rx) = mpsc::channel(QUEUE);
        let device = Arc::new(Device {
            secret: secret.to_owned(),
            ip,
            inner: Mutex::new(Inner {
                host: tx,
                generation,
                pending: HashMap::new(),
                next_rid: 0,
            }),
            upload_budget: Semaphore::new(DEVICE_MAX_UPLOAD_KIB),
            cleared: Notify::new(),
            replaced: Notify::new(),
        });
        devices.insert(id.to_owned(), Arc::clone(&device));
        if let Some(previous) = previous {
            // Its pending requests fail; its session closes.
            previous.lock().pending.clear();
            previous.cleared.notify_waiters();
            previous.replaced.notify_one();
        }
        Ok((device, rx, generation))
    }

    /// Connection `generation` is closed: the tunnel disappears, unless a new connection
    /// has already taken it back. Its pending requests fail right away.
    pub fn detach(&self, id: &str, generation: u64) {
        let mut devices = self.lock();
        if devices
            .get(id)
            .is_some_and(|d| d.lock().generation == generation)
            && let Some(device) = devices.remove(id)
        {
            device.lock().pending.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const IP: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));
    const OTHER: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 3));
    const ID: &str = "0123456789abcdef0123456789abcdef";
    const SECRET: &str = "fedcba9876543210fedcba9876543210";

    #[test]
    fn tokens_are_long_hex() {
        assert!(is_token(ID));
        assert!(!is_token("0123"));
        assert!(!is_token(&"z".repeat(32)));
        assert!(!is_token(&"a".repeat(65)));
    }

    #[test]
    fn only_the_secret_reattaches() {
        let devices = Devices::default();
        let (_, _rx, first) = devices.attach(ID, SECRET, IP, 10, 3).unwrap();
        assert_eq!(
            devices.attach(ID, &"0".repeat(32), OTHER, 10, 3).err(),
            Some(AttachError::Taken)
        );
        let (_, _rx2, second) = devices.attach(ID, SECRET, OTHER, 10, 3).unwrap();
        // The old connection closing does not detach the new one.
        devices.detach(ID, first);
        assert!(devices.get(ID).is_some());
        devices.detach(ID, second);
        assert!(devices.is_empty());
    }

    #[test]
    fn limits_per_relay_and_per_address() {
        let devices = Devices::default();
        let id = |i: usize| format!("{i:032x}");
        let mut keep = Vec::new();
        for i in 0..2 {
            keep.push(devices.attach(&id(i), SECRET, IP, 3, 2).unwrap());
        }
        assert_eq!(
            devices.attach(&id(2), SECRET, IP, 3, 2).err(),
            Some(AttachError::TooManyForAddress)
        );
        keep.push(devices.attach(&id(3), SECRET, OTHER, 3, 2).unwrap());
        assert_eq!(
            devices.attach(&id(4), SECRET, OTHER, 3, 2).err(),
            Some(AttachError::Full)
        );
        assert_eq!(devices.len(), 3);
    }

    #[test]
    fn a_device_changing_address_counts_there() {
        let devices = Devices::default();
        let id = |i: usize| format!("{i:032x}");
        let mut keep = Vec::new();
        for i in 0..2 {
            keep.push(devices.attach(&id(i), SECRET, IP, 10, 2).unwrap());
            keep.push(devices.attach(&id(i), SECRET, OTHER, 10, 2).unwrap());
        }
        // Both moved: the first address is free again, the second one is full.
        keep.push(devices.attach(&id(2), SECRET, IP, 10, 2).unwrap());
        assert_eq!(
            devices.attach(&id(2), SECRET, OTHER, 10, 2).err(),
            Some(AttachError::TooManyForAddress)
        );
        // Refused, it keeps its connection; from its own address, it always comes back.
        assert!(devices.get(&id(2)).is_some());
        assert!(devices.attach(&id(2), SECRET, IP, 10, 2).is_ok());
        assert!(devices.attach(&id(0), SECRET, OTHER, 10, 2).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_full_queue_does_not_outlast_the_timeout() {
        let devices = Devices::default();
        // Attached, but its connection takes nothing from the queue.
        let (device, _rx, _) = devices.attach(ID, SECRET, IP, 10, 3).unwrap();
        for _ in 0..QUEUE {
            let call = device.forward(OTHER, "x".into(), Duration::from_millis(10));
            assert_eq!(call.await, Err(ForwardError::Busy));
        }
        let started = tokio::time::Instant::now();
        let call = device.forward(OTHER, "x".into(), DEVICE_TIMEOUT);
        let ended = tokio::time::timeout(DEVICE_TIMEOUT * 2, call).await;
        assert_eq!(ended, Ok(Err(ForwardError::Busy)));
        assert_eq!(started.elapsed(), DEVICE_TIMEOUT);
        assert!(!device.awaits_answer());
    }

    /// `device::run` creates the future, checks `awaits_answer`, and only then waits on it.
    #[tokio::test]
    async fn a_waiter_leaving_before_the_first_poll_is_noticed() {
        let devices = Devices::default();
        let (device, _rx, _) = devices.attach(ID, SECRET, IP, 10, 3).unwrap();
        let mut call = Box::pin(device.forward(OTHER, "abc".into(), DEVICE_TIMEOUT));
        assert!(futures_util::poll!(&mut call).is_pending());

        let cleared = device.waiters_cleared().notified();
        assert!(device.awaits_answer());
        drop(call);
        let woken = tokio::time::timeout(Duration::from_secs(1), cleared).await;
        assert!(woken.is_ok(), "the last waiter left unnoticed");
    }

    #[tokio::test]
    async fn a_closed_connection_fails_its_pending_requests() {
        let devices = Devices::default();
        let (device, mut rx, generation) = devices.attach(ID, SECRET, IP, 10, 3).unwrap();
        let call =
            tokio::spawn(async move { device.forward(OTHER, "x".into(), DEVICE_TIMEOUT).await });
        assert!(rx.recv().await.is_some());
        devices.detach(ID, generation);
        let ended = tokio::time::timeout(Duration::from_secs(5), call).await;
        assert_eq!(ended.unwrap().unwrap(), Err(ForwardError::Offline));
    }

    #[tokio::test]
    async fn requests_reach_the_device_and_come_back() {
        let devices = Devices::default();
        let (device, mut rx, _) = devices.attach(ID, SECRET, IP, 10, 3).unwrap();
        let answering = Arc::clone(&device);
        tokio::spawn(async move {
            if let Some(ToDevice::Request { rid, body, .. }) = rx.recv().await {
                // Registered before it reached the connection: no answer without it.
                if !answering.awaits_answer() {
                    return;
                }
                answering.respond(
                    rid,
                    Reply {
                        status: 200,
                        body: format!("re:{body}"),
                    },
                );
            }
        });
        assert!(!device.awaits_answer());
        let reply = device
            .forward(OTHER, "x".into(), DEVICE_TIMEOUT)
            .await
            .unwrap();
        assert_eq!(reply.body, "re:x");
        assert!(!device.awaits_answer());
    }
}
