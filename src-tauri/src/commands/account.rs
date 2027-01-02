//! What belongs to an account is cleared when another account signs in, and only then (#408):
//! signing out and in again with the same account loses nothing, and a session lost along the way
//! leaves nothing to the next account.
//!
//! Cleared: listening and search histories, sidebar pins, sorts of the lists, custom smart
//! playlists, queue with its history, Last.fm and ListenBrainz accounts. The copies of the lists
//! (`snapshots`) go there too, and at each sign-out and sign-in.

use std::sync::Arc;

use super::play_stats::blocking;
use super::{AppState, CmdResult, err, play_history, search_history, settings, shortcuts};
use crate::integrations::scrobble::{lastfm, listenbrainz};
use crate::store::Store;

/// One claim at a time: the sign-in and the launch may both ask.
static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `user` has a session here, just opened or restored. A restored one is only another account's
/// when the app was closed in the middle of a sign-in. A failure is only logged: the session is
/// open, and the next launch tries again.
pub(super) async fn claim(state: &AppState, user: u64) {
    let Some(store) = state.store.clone() else {
        return;
    };
    let _guard = LOCK.lock().await;
    match blocking(&store, move |s| belongs_to_another(s, user)).await {
        Ok(false) => {}
        Ok(true) => {
            tracing::info!("another account signed in: data of the former one cleared");
            if let Err(e) = clear_former(state, user).await {
                tracing::error!("data of the former account not cleared: {e}");
            }
        }
        Err(e) => tracing::warn!("account of the kept data unreadable: {e}"),
    }
}

/// Whose data is kept: `user`'s from now on if nobody is known, as on the first launch of a version
/// that notes it.
fn belongs_to_another(store: &Store, user: u64) -> crate::store::Result<bool> {
    if store.owner()?.is_none() {
        store.set_owner(user)?;
    }
    Ok(!store.is_for(user)?)
}

async fn clear_former(state: &AppState, user: u64) -> CmdResult<()> {
    let Some(store) = state.store.clone() else {
        return Ok(());
    };
    // First: a listen counted meanwhile would join the next account's.
    if let Err(e) = crate::player::forget_account(&state.player).await {
        tracing::warn!("queue of the former account not emptied: {e}");
    }
    // Both, even if the first one fails. A locked keyring is not an error here: keeping the former
    // owner for it would clear the data of the new one at each launch.
    let left = (
        lastfm::leave(Arc::clone(&store)).await,
        listenbrainz::leave(Arc::clone(&store)).await,
    );
    left.0.and(left.1)?;
    // Neither a change of the settings nor an import of the history in the middle.
    let _settings = settings::UI_SETTINGS_LOCK.lock().await;
    let _history = play_history::REWRITE_LOCK.lock().await;
    let handed_over = tokio::task::spawn_blocking(move || hand_over(&store, user));
    handed_over.await.map_err(err)?.map_err(err)?;
    super::play_stats::allow_backfill();
    shortcuts::sync(&[]);
    Ok(())
}

fn hand_over(store: &Store, user: u64) -> crate::store::Result<()> {
    let kept = settings::without_account(store)?;
    store.hand_over(user, &[search_history::KEY], (settings::KEY_UI, &kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::{UiSettings, load_from};

    /// What user 1 left: a search, a pin, a sort and an open folder, with settings of the device.
    fn left_by_the_first() -> Store {
        let store = Store::in_memory().unwrap();
        assert!(!belongs_to_another(&store, 1).unwrap());
        store.set_setting(search_history::KEY, &["jazz"]).unwrap();
        let settings: UiSettings = serde_json::from_str(
            r#"{"pins":[{"kind":"likedTracks"}],
                "sorts":[{"list":"likedTracks","key":"title","descending":false}],
                "libraryTree":{"open":true,"playlists":true,
                    "folders":["ff035142-e782-4731-899a-c815500743c5"]},
                "releaseNotifications":true}"#,
        )
        .unwrap();
        assert_eq!((settings.pins.len(), settings.sorts.len()), (1, 1));
        assert_eq!(settings.library_tree.folders.len(), 1);
        store.set_setting(settings::KEY_UI, &settings).unwrap();
        store
    }

    fn searches(store: &Store) -> Option<Vec<String>> {
        store.get_setting(search_history::KEY).unwrap()
    }

    #[test]
    fn the_same_account_finds_everything_again() {
        let store = left_by_the_first();
        assert!(!belongs_to_another(&store, 1).unwrap());
        assert_eq!(searches(&store).unwrap(), ["jazz"]);
    }

    #[test]
    fn another_account_only_gets_the_settings_of_the_device() {
        let store = left_by_the_first();
        assert!(belongs_to_another(&store, 2).unwrap());
        // Still the former one's until everything is cleared.
        assert!(belongs_to_another(&store, 2).unwrap());
        hand_over(&store, 2).unwrap();
        assert!(!belongs_to_another(&store, 2).unwrap());
        assert_eq!(searches(&store), None);
        let settings = load_from(Some(&store));
        assert!(settings.pins.is_empty() && settings.sorts.is_empty());
        assert!(settings.library_tree.folders.is_empty());
        assert!(settings.library_tree.open && settings.library_tree.playlists);
        assert!(settings.release_notifications);
        assert!(belongs_to_another(&store, 1).unwrap());
    }
}
