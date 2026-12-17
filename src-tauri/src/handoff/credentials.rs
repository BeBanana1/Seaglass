//! Link kept in the credential store (Credential Manager, Keystore on Android).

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
/// build of the app could not read back (it would lose the link).
const KEYRING_LAN: &str = "handoff-lan";

fn entry(user: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, user).map_err(|e| e.to_string())
}

fn delete(user: &str) -> Result<(), String> {
    match entry(user)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Linked computer, `None` if there is none (or if the stored link is damaged).
pub async fn load() -> Result<Option<Link>, String> {
    blocking(|| {
        let link = match entry(KEYRING_USER)?.get_password() {
            Ok(stored) => Link::parse(&stored),
            Err(keyring::Error::NoEntry) => None,
            Err(e) => return Err(e.to_string()),
        };
        let Some(link) = link else { return Ok(None) };
        // Relay route damaged or missing: the link stays, without it.
        let relay = entry(KEYRING_RELAY)?
            .get_password()
            .ok()
            .and_then(|json| serde_json::from_str::<RelayRoute>(&json).ok())
            .filter(|r| {
                super::valid_relay_url(&r.url).is_some()
                    && super::sealed::TunnelKey::parse(&r.key).is_some()
            });
        let pinned = read_pin()?;
        Ok(Some(link.with_relay(relay).loaded(pinned.as_deref())))
    })
    .await
}

/// Address of the PC pinned to sealed calls, if any: a link made again to it stays pinned
/// (`Link::relinking`).
pub async fn pinned_base() -> Result<Option<String>, String> {
    blocking(read_pin).await
}

/// Unreadable pin: an error, not "no pin", which would allow plain HTTP.
fn read_pin() -> Result<Option<String>, String> {
    match entry(KEYRING_LAN)?.get_password() {
        Ok(base) => Ok(Some(base)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Keeps (or forgets) the relay route of the linked computer.
pub async fn save_relay(route: Option<RelayRoute>) -> Result<(), String> {
    blocking(move || match route {
        Some(route) => {
            let json = serde_json::to_string(&route).map_err(|e| e.to_string())?;
            entry(KEYRING_RELAY)?
                .set_password(&json)
                .map_err(|e| e.to_string())
        }
        None => delete(KEYRING_RELAY),
    })
    .await
}

/// Keeps `link`, with the sealed-calls pin learned while checking it: a link made again
/// starts from what the PC answered then.
pub async fn save(link: &Link) -> Result<(), String> {
    let stored = link.stored();
    let pin = link.pin_to_keep();
    blocking(move || {
        entry(KEYRING_USER)?
            .set_password(&stored)
            .map_err(|e| e.to_string())?;
        match pin {
            Some(base) => entry(KEYRING_LAN)?
                .set_password(&base)
                .map_err(|e| e.to_string()),
            None => delete(KEYRING_LAN),
        }
    })
    .await
}

/// Keeps the pin of the stored link at `base`: it has just answered sealed calls.
pub(super) async fn save_pin(base: String) -> Result<(), String> {
    blocking(move || {
        entry(KEYRING_LAN)?
            .set_password(&base)
            .map_err(|e| e.to_string())
    })
    .await
}

pub async fn clear() -> Result<(), String> {
    save_relay(None).await?;
    PREFER_RELAY.store(false, Ordering::Relaxed);
    super::lan::forget_all();
    blocking(|| {
        delete(KEYRING_LAN)?;
        delete(KEYRING_USER)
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
