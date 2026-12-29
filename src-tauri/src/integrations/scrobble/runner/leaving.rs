//! Another TIDAL account signs in (#408): the scrobbling account goes with the former one. The
//! keyring can be locked then, on Linux mostly: nothing is sent to it anymore all the same, and it
//! is forgotten at a later launch. A note in the database says so until it is done.

use std::sync::Arc;

use super::{Backend, Channel, blocking, credentials, err};
use crate::store::Store;

fn key(service: &str) -> String {
    format!("scrobble.leaving.{service}")
}

fn note(store: &Store, service: &str, leaving: bool) -> Result<(), String> {
    store.set_setting(&key(service), &leaving).map_err(err)
}

/// Forgets the account noted as left, if any. The note only goes once it is forgotten.
fn finish(
    store: &Store,
    service: &str,
    forget: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if store.get_setting(&key(service)).map_err(err)? != Some(true) {
        return Ok(());
    }
    forget()?;
    note(store, service, false)
}

/// The stored account, unless it was left: it is forgotten first, and not read while it cannot be.
pub(super) fn load<B: Backend>(
    store: Option<&Store>,
) -> Result<Option<(B::Secret, String)>, String> {
    if let Some(store) = store {
        finish(store, B::SERVICE, credentials::forget::<B>)?;
    }
    credentials::load::<B>()
}

/// Another account was connected: its entry replaced the one to forget.
pub(super) fn replaced(store: &Store, service: &str) {
    if let Err(e) = finish(store, service, || Ok(())) {
        tracing::warn!("{service}: the new account will have to be connected again: {e}");
    }
}

impl<B: Backend> Channel<B> {
    /// Nothing goes to the connected account from now on. An error only if this could not be noted:
    /// the next launch would find the account again. Its queue goes with the rest of the former
    /// account (`Store::hand_over`). `store`: this channel has none in a build without the
    /// service's credentials.
    pub async fn leave(&self, store: Arc<Store>) -> Result<(), String> {
        let _turn = self.changing.lock().await;
        self.loading.settle();
        self.account.send_replace(None);
        blocking(move || {
            note(&store, B::SERVICE, true)?;
            if let Err(e) = finish(&store, B::SERVICE, credentials::forget::<B>) {
                tracing::warn!("{}: account forgotten at a later launch: {e}", B::NAME);
            }
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_keyring_is_asked_again_until_it_forgets() {
        let store = Store::in_memory().unwrap();
        let locked = || Err("locked".to_owned());
        // Nothing to forget: the keyring is left alone.
        assert_eq!(finish(&store, "lastfm", locked), Ok(()));
        note(&store, "lastfm", true).unwrap();
        for _ in 0..2 {
            assert_eq!(finish(&store, "lastfm", locked), locked());
        }
        assert_eq!(finish(&store, "listenbrainz", locked), Ok(()));
        assert_eq!(finish(&store, "lastfm", || Ok(())), Ok(()));
        assert_eq!(finish(&store, "lastfm", locked), Ok(()));
    }

    #[test]
    fn an_account_connected_since_is_not_forgotten() {
        let store = Store::in_memory().unwrap();
        note(&store, "lastfm", true).unwrap();
        replaced(&store, "lastfm");
        let forget = || panic!("the new account");
        assert_eq!(finish(&store, "lastfm", forget), Ok(()));
    }
}
