//! Where a scrobbling account is kept: one keyring entry per service (`Backend::KEYRING_USER`),
//! the secret and the user name as JSON. Blocking calls: the runner makes them off the async
//! workers.

use serde::{Deserialize, Serialize};

use super::{Backend, err};

const KEYRING_SERVICE: &str = "seaglass";

/// Form kept in the keyring.
#[derive(Serialize, Deserialize)]
struct Saved {
    token: String,
    user: String,
}

/// The saved secret and user name; `None` without an entry, or with one this build cannot read.
pub(super) fn load<B: Backend>() -> Result<Option<(B::Secret, String)>, String> {
    let json = match entry::<B>()?.get_password() {
        Ok(json) => json,
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(err(e)),
    };
    let Ok(saved) = serde_json::from_str::<Saved>(&json) else {
        return Ok(None);
    };
    Ok(B::parse_secret(&saved.token).map(|secret| (secret, saved.user)))
}

pub(super) fn save<B: Backend>(token: String, user: String) -> Result<(), String> {
    let json = serde_json::to_string(&Saved { token, user }).map_err(err)?;
    entry::<B>()?.set_password(&json).map_err(err)
}

/// Removes the entry; already gone is not an error.
pub(super) fn forget<B: Backend>() -> Result<(), String> {
    match entry::<B>()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(err(e)),
    }
}

fn entry<B: Backend>() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, B::KEYRING_USER).map_err(err)
}
