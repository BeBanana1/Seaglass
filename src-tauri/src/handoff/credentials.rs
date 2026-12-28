//! Link kept in the credential store (Credential Manager, Keystore on Android).

use std::sync::Mutex;
use std::sync::atomic::Ordering;

use super::Link;
use super::transport::PREFER_RELAY;
use crate::jam::remote::RelayRoute;

const KEYRING_SERVICE: &str = "seaglass";
const KEYRING_USER: &str = "handoff-link";
/// Online address and tunnel key (gitea#430), JSON of `RelayRoute`.
const KEYRING_RELAY: &str = "handoff-relay";
/// Address of the PC that answered sealed calls (#226, `lan.rs`): plain HTTP is refused
/// with it from then on. Its own entry rather than a suffix of the link's, which an older
/// build of the app could not read back (it would lose the link). Two addresses separated by a
/// space while the link moves from one to the other ([`move_link`]).
const KEYRING_LAN: &str = "handoff-lan";

/// The link and its pin are two entries: one change at a time, so that a link following its PC
/// (#388) never brings back one that was just removed or replaced.
static CHANGES: Mutex<()> = Mutex::new(());

/// The system's credential store, or a fake in the tests.
trait Vault {
    /// `Ok(None)` when there is no entry.
    fn read(&self, user: &str) -> Result<Option<String>, String>;
    fn write(&self, user: &str, value: &str) -> Result<(), String>;
    fn delete(&self, user: &str) -> Result<(), String>;
}

struct Keyring;

impl Keyring {
    fn entry(user: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, user).map_err(|e| e.to_string())
    }
}

impl Vault for Keyring {
    fn read(&self, user: &str) -> Result<Option<String>, String> {
        match Self::entry(user)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write(&self, user: &str, value: &str) -> Result<(), String> {
        Self::entry(user)?
            .set_password(value)
            .map_err(|e| e.to_string())
    }

    fn delete(&self, user: &str) -> Result<(), String> {
        match Self::entry(user)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Linked computer, `None` if there is none (or if the stored link is damaged).
pub async fn load() -> Result<Option<Link>, String> {
    blocking(|| load_from(&Keyring)).await
}

fn load_from(vault: &impl Vault) -> Result<Option<Link>, String> {
    let Some(link) = stored_link(vault)? else {
        return Ok(None);
    };
    // Relay route damaged or missing: the link stays, without it.
    let relay = vault
        .read(KEYRING_RELAY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str::<RelayRoute>(&json).ok())
        .filter(|r| {
            super::valid_relay_url(&r.url).is_some()
                && super::sealed::TunnelKey::parse(&r.key).is_some()
        });
    // Unreadable pin: an error, not "no pin", which would allow plain HTTP.
    let pin = vault.read(KEYRING_LAN)?;
    let pinned = pin.is_some_and(|pin| covers(&pin, &link.base));
    let base = link.base.clone();
    Ok(Some(
        link.with_relay(relay)
            .loaded(pinned.then_some(base.as_str())),
    ))
}

fn stored_link(vault: &impl Vault) -> Result<Option<Link>, String> {
    Ok(vault
        .read(KEYRING_USER)?
        .and_then(|stored| Link::parse(&stored)))
}

fn covers(pin: &str, base: &str) -> bool {
    pin.split(' ').any(|pinned| pinned == base)
}

/// Address of `link`, being made, if its PC is the one pinned to sealed calls: a link made
/// again to it stays pinned (`Link::relinking`). Known by its address or by its code, since its
/// address may have changed (#388).
pub async fn pinned_base(link: &Link) -> Result<Option<String>, String> {
    let (base, code) = (link.base.clone(), link.code.clone());
    blocking(move || pinned_in(&Keyring, base, &code)).await
}

fn pinned_in(vault: &impl Vault, base: String, code: &str) -> Result<Option<String>, String> {
    let Some(pin) = vault.read(KEYRING_LAN)? else {
        return Ok(None);
    };
    let same_pc = covers(&pin, &base)
        || stored_link(vault)?.is_some_and(|l| l.code == code && covers(&pin, &l.base));
    Ok(same_pc.then_some(base))
}

/// Keeps (or forgets) the relay route of the linked computer.
pub async fn save_relay(route: Option<RelayRoute>) -> Result<(), String> {
    blocking(move || match route {
        Some(route) => {
            let json = serde_json::to_string(&route).map_err(|e| e.to_string())?;
            Keyring.write(KEYRING_RELAY, &json)
        }
        None => Keyring.delete(KEYRING_RELAY),
    })
    .await
}

/// Keeps `link`, with the sealed-calls pin learned while checking it: a link made again
/// starts from what the PC answered then.
pub async fn save(link: &Link) -> Result<(), String> {
    let stored = link.stored();
    let pin = link.pin_to_keep();
    changing(move || {
        Keyring.write(KEYRING_USER, &stored)?;
        match pin {
            Some(base) => Keyring.write(KEYRING_LAN, &base),
            None => Keyring.delete(KEYRING_LAN),
        }
    })
    .await
}

/// Keeps the pin of the stored link at `base`: it has just answered sealed calls.
pub(super) async fn save_pin(base: String) -> Result<(), String> {
    changing(move || pin_stored(&Keyring, &base)).await
}

/// Only for the stored link: one that moved or was replaced meanwhile (#388) keeps its own pin.
fn pin_stored(vault: &impl Vault, base: &str) -> Result<(), String> {
    match stored_link(vault)? {
        Some(link) if link.base == base => vault.write(KEYRING_LAN, base),
        _ => Ok(()),
    }
}

/// The stored link follows its PC to the address of `link`, which answered a sealed call (#388).
pub(super) async fn follow(link: &Link) -> Result<(), String> {
    let link = link.clone();
    changing(move || move_link(&Keyring, &link)).await
}

/// Never an address without its pin, even interrupted between two writes: it would allow plain
/// HTTP there (#226). The pin holds both addresses while the link goes from one to the other.
/// Nothing for a link removed, or made with another code, meanwhile.
fn move_link(vault: &impl Vault, link: &Link) -> Result<(), String> {
    let Some(old) = stored_link(vault)?.filter(|old| old.code == link.code) else {
        return Ok(());
    };
    vault.write(KEYRING_LAN, &format!("{} {}", old.base, link.base))?;
    vault.write(KEYRING_USER, &link.stored())?;
    vault.write(KEYRING_LAN, &link.base)
}

pub async fn clear() -> Result<(), String> {
    save_relay(None).await?;
    PREFER_RELAY.store(false, Ordering::Relaxed);
    super::lan::forget_all();
    super::find::forget_all();
    changing(|| {
        Keyring.delete(KEYRING_LAN)?;
        Keyring.delete(KEYRING_USER)
    })
    .await
}

/// A change of the link or its pin, alone.
async fn changing<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    blocking(move || {
        let _alone = CHANGES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f()
    })
    .await
}

/// `keyring` is synchronous (and blocking on Android, a call to the Keystore).
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use super::*;

    const OLD: &str = "http://192.168.1.20:47801/";
    const NEW: &str = "http://192.168.1.31:47801/";
    const CODE: &str = "AB23CDEF45GH";

    /// Refuses every write past the first `writes`, as if the app had been killed there.
    struct FakeVault {
        entries: RefCell<HashMap<String, String>>,
        writes: Cell<usize>,
    }

    impl FakeVault {
        fn linked(base: &str, pin: Option<&str>) -> Self {
            let mut entries = HashMap::from([(KEYRING_USER.to_owned(), format!("{base}#{CODE}"))]);
            if let Some(pin) = pin {
                entries.insert(KEYRING_LAN.to_owned(), pin.to_owned());
            }
            Self {
                entries: RefCell::new(entries),
                writes: Cell::new(usize::MAX),
            }
        }

        fn pin(&self) -> Option<String> {
            self.entries.borrow().get(KEYRING_LAN).cloned()
        }
    }

    impl Vault for FakeVault {
        fn read(&self, user: &str) -> Result<Option<String>, String> {
            Ok(self.entries.borrow().get(user).cloned())
        }

        fn write(&self, user: &str, value: &str) -> Result<(), String> {
            let left = self.writes.get().checked_sub(1).ok_or("killed")?;
            self.writes.set(left);
            self.entries
                .borrow_mut()
                .insert(user.to_owned(), value.to_owned());
            Ok(())
        }

        fn delete(&self, user: &str) -> Result<(), String> {
            self.entries.borrow_mut().remove(user);
            Ok(())
        }
    }

    fn link(base: &str) -> Link {
        Link::parse(&format!("{base}#{CODE}")).unwrap()
    }

    #[test]
    fn a_moving_link_is_never_without_its_pin() {
        for writes in 0..=3 {
            let vault = FakeVault::linked(OLD, Some(OLD));
            vault.writes.set(writes);
            assert_eq!(move_link(&vault, &link(NEW)).is_ok(), writes == 3);
            let loaded = load_from(&vault).unwrap().unwrap();
            assert!(loaded.lan.sealed, "after {writes} writes");
            assert_eq!(loaded.base, if writes < 2 { OLD } else { NEW });
        }
    }

    #[test]
    fn a_moved_link_leaves_nothing_of_its_old_address() {
        // Linked before the pin (#226): the new address is pinned all the same.
        for pin in [Some(OLD), None] {
            let vault = FakeVault::linked(OLD, pin);
            move_link(&vault, &link(NEW)).unwrap();
            assert_eq!(vault.pin().as_deref(), Some(NEW));
        }
    }

    #[test]
    fn a_link_removed_or_replaced_meanwhile_does_not_move() {
        let vault = FakeVault::linked(OLD, Some(OLD));
        vault.delete(KEYRING_USER).unwrap();
        vault.delete(KEYRING_LAN).unwrap();
        move_link(&vault, &link(NEW)).unwrap();
        assert!(vault.entries.borrow().is_empty(), "unlinked stays unlinked");

        let vault = FakeVault::linked(OLD, None);
        let other = Link::parse(&format!("{NEW}#ZZ23CDEF45GH")).unwrap();
        move_link(&vault, &other).unwrap();
        assert_eq!(load_from(&vault).unwrap().unwrap().base, OLD);
        assert_eq!(vault.pin(), None);
    }

    /// A copy of the link still at the old address must not take the pin back there.
    #[test]
    fn only_the_stored_link_is_pinned() {
        let vault = FakeVault::linked(NEW, Some(NEW));
        pin_stored(&vault, OLD).unwrap();
        assert_eq!(vault.pin().as_deref(), Some(NEW));
        let vault = FakeVault::linked(OLD, None);
        pin_stored(&vault, OLD).unwrap();
        assert_eq!(vault.pin().as_deref(), Some(OLD));
    }

    /// Linking the PC again at the address it had before it moved: still pinned, or whoever has
    /// that address now would be sent the code in plain HTTP.
    #[test]
    fn the_pin_also_knows_the_pc_by_its_code() {
        let vault = FakeVault::linked(NEW, Some(NEW));
        let pinned = |base: &str, code: &str| pinned_in(&vault, base.to_owned(), code).unwrap();
        assert_eq!(pinned(NEW, CODE).as_deref(), Some(NEW));
        assert_eq!(pinned(OLD, CODE).as_deref(), Some(OLD));
        // "New code" on the same PC, then another PC.
        assert_eq!(pinned(NEW, "ZZ23CDEF45GH").as_deref(), Some(NEW));
        assert_eq!(pinned(OLD, "ZZ23CDEF45GH"), None);
        let vault = FakeVault::linked(NEW, None);
        assert_eq!(pinned_in(&vault, NEW.to_owned(), CODE).unwrap(), None);
    }
}
