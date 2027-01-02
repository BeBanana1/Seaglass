//! End-to-end test build (#111, `e2e` feature, never shipped): what keeps a test run away
//! from the maintainer's real install and from TIDAL. The suite itself is in `e2e/` at the
//! root of the repository (`docs/release.md`, "End-to-end tests").
//!
//! - TIDAL requests go to the local fake server (`tidal/e2e.rs`).
//! - Playback goes to a fake engine (`engine.rs`): no mpv.
//! - Secrets live in memory for the process (`keyring` store below): the Credential Manager is
//!   never read nor written, so no real TIDAL token, scrobbling account or linked computer
//!   is ever seen. The TIDAL refresh token is a fixed fake one, accepted by the fake server.
//! - The identifier is different (`e2e/tauri.e2e.conf.json`): own data folder, own single
//!   instance lock.

pub mod engine;

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use keyring::credential::{Credential, CredentialApi, CredentialBuilderApi};

/// Refresh token the fake server accepts (`e2e/server.mjs`).
const REFRESH_TOKEN: &str = "e2e-refresh-token";

/// Before anything reads a secret: every `keyring::Entry` of the process uses the memory store.
pub fn init() {
    let store = Store::default();
    store.set(
        ("seaglass", "tidal-refresh-token"),
        REFRESH_TOKEN.as_bytes().to_vec(),
    );
    keyring::set_default_credential_builder(Box::new(Builder(store)));
}

/// Highlights of "What's new" (#515) to show instead of the embedded ones, as the text of a
/// `highlights.json`: `pnpm demo:app --whats-new`, and the smoke tests. Empty: none given.
pub fn highlights() -> Option<String> {
    std::env::var("SEAGLASS_E2E_HIGHLIGHTS")
        .ok()
        .filter(|text| !text.is_empty())
}

type Key = (String, String);

/// Secrets of the process, by (service, user).
#[derive(Default, Clone)]
struct Store(Arc<Mutex<HashMap<Key, Vec<u8>>>>);

impl Store {
    fn set(&self, (service, user): (&str, &str), secret: Vec<u8>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((service.to_owned(), user.to_owned()), secret);
    }
}

struct Builder(Store);

impl CredentialBuilderApi for Builder {
    fn build(
        &self,
        _target: Option<&str>,
        service: &str,
        user: &str,
    ) -> keyring::Result<Box<Credential>> {
        Ok(Box::new(Entry {
            store: self.0.clone(),
            key: (service.to_owned(), user.to_owned()),
        }))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Debug)]
struct Entry {
    store: Store,
    key: Key,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Store")
    }
}

impl Entry {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<Key, Vec<u8>>) -> T) -> T {
        f(&mut self.store.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl CredentialApi for Entry {
    fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
        self.with(|m| m.insert(self.key.clone(), secret.to_vec()));
        Ok(())
    }

    fn get_secret(&self) -> keyring::Result<Vec<u8>> {
        self.with(|m| m.get(&self.key).cloned())
            .ok_or(keyring::Error::NoEntry)
    }

    fn delete_credential(&self) -> keyring::Result<()> {
        self.with(|m| m.remove(&self.key))
            .map(drop)
            .ok_or(keyring::Error::NoEntry)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_share_the_process_store() {
        let builder = Builder(Store::default());
        let a = builder.build(None, "s", "u").unwrap();
        let b = builder.build(None, "s", "u").unwrap();
        assert!(matches!(a.get_secret(), Err(keyring::Error::NoEntry)));
        a.set_password("secret").unwrap();
        assert_eq!(b.get_password().unwrap(), "secret");
        b.delete_credential().unwrap();
        assert!(matches!(
            a.delete_credential(),
            Err(keyring::Error::NoEntry)
        ));
    }
}
