//! Discord accounts seen on this computer, and which of them show the presence (#498).
//!
//! By account and not by pipe: a client takes the first free pipe when it starts, so its number
//! changes with the order they start in (#493). The first account seen is on, the next ones wait to
//! be turned on: a missing presence is one click away, one shown to the wrong people is not taken
//! back.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{Mutex, watch};

use crate::i18n::tr;
use crate::store::Store;

/// A key of its own, not a field of `UiSettings`: the page saves those as a whole, and would undo
/// an account added here since it read them.
const KEY: &str = "discord.accounts";
/// Names come from outside; Discord's have 32 characters at most.
const MAX_NAME: usize = 64;
/// Far more than anyone signs in to on one computer (#538): any program can open a Discord pipe and
/// announce an account of its own.
const MAX_ACCOUNTS: usize = 32;

/// The account a client is signed in to, as it says when Seaglass connects. Empty if it does not
/// say: these clients count as one account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct User {
    pub id: String,
    username: String,
    name: String,
}

impl User {
    /// From the `READY` event. `global_name`, the display name, is not in Discord's documentation of
    /// this event but is sent; an account may have none.
    pub fn from_ready(payload: &Value) -> Self {
        let user = &payload["data"]["user"];
        let text = |key: &str| -> String {
            let text = user[key].as_str().unwrap_or_default().trim();
            text.chars().take(MAX_NAME).collect()
        };
        let username = text("username");
        let name = Some(text("global_name")).filter(|n| !n.is_empty());
        Self {
            id: text("id"),
            name: name.unwrap_or_else(|| username.clone()),
            username,
        }
    }
}

/// A Discord account seen on this computer. A missing field takes its default, `on` included: the
/// presence never goes to an account by mistake.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct DiscordAccount {
    pub id: String,
    /// Display name; two accounts can have the same.
    pub name: String,
    /// Unique, unlike the name.
    pub username: String,
    /// Shows the presence.
    pub on: bool,
}

/// True if the presence goes to the account `id`.
pub fn is_on(accounts: &[DiscordAccount], id: &str) -> bool {
    accounts.iter().any(|a| a.on && a.id == id)
}

/// Adds the account, or takes its new name. True if the list changed. In a full list, it takes the
/// place of the oldest one turned off, which comes back turned off if it is seen again; with all of
/// them on, it is left out.
fn note(accounts: &mut Vec<DiscordAccount>, user: &User) -> bool {
    let User { id, username, name } = user;
    if let Some(known) = accounts.iter_mut().find(|a| a.id == *id) {
        let changed = known.name != *name || known.username != *username;
        known.name.clone_from(name);
        known.username.clone_from(username);
        return changed;
    }
    let before = accounts.len();
    // More than one to remove if the list was saved before this limit.
    while accounts.len() >= MAX_ACCOUNTS {
        let Some(oldest) = accounts.iter().position(|a| !a.on) else {
            return accounts.len() != before;
        };
        accounts.remove(oldest);
    }
    accounts.push(DiscordAccount {
        id: id.clone(),
        name: name.clone(),
        username: username.clone(),
        on: accounts.is_empty(),
    });
    true
}

/// Without the app's handle, which the tests on Windows cannot hold (`docs/player.md`): the page gets
/// the list from `commands::settings::discord`.
#[derive(Default)]
pub struct Accounts {
    list: watch::Sender<Vec<DiscordAccount>>,
    store: Option<Arc<Store>>,
    /// One change at a time: two clients that answer together would each save a list without the
    /// other, and both be the first.
    changing: Mutex<()>,
}

impl Accounts {
    pub fn load(store: Option<Arc<Store>>) -> Self {
        let saved = store.as_ref().map(|s| s.get_setting(KEY));
        let list = saved.unwrap_or(Ok(None)).unwrap_or_else(|e| {
            tracing::warn!("Discord accounts not read: {e}");
            None
        });
        Self {
            list: watch::Sender::new(list.unwrap_or_default()),
            store,
            ..Self::default()
        }
    }

    pub fn list(&self) -> Vec<DiscordAccount> {
        self.list.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Vec<DiscordAccount>> {
        self.list.subscribe()
    }

    /// A client is signed in to this account. In a task of its own, which goes on without its caller:
    /// turning the presence off stops the clients, and stopped halfway, the account would be saved
    /// without being in the list, or saved after a later choice.
    pub async fn seen(self: &Arc<Self>, user: User) {
        let accounts = Arc::clone(self);
        let adding = tokio::spawn(async move { accounts.add(&user).await });
        if let Err(e) = adding.await {
            tracing::warn!("Discord accounts not updated: {e}");
        }
    }

    async fn add(&self, user: &User) {
        let _turn = self.changing.lock().await;
        let mut list = self.list();
        if !note(&mut list, user) {
            return;
        }
        // Kept until the app closes even so: the account is there, and has to be offered.
        if let Err(e) = self.save(&list).await {
            tracing::warn!("Discord accounts not saved: {e}");
        }
        self.list.send_replace(list);
    }

    /// The user's choice for an account, applied at once. Not saved, nothing changes.
    pub async fn set(&self, id: &str, on: bool) -> Result<(), String> {
        let _turn = self.changing.lock().await;
        let mut list = self.list();
        let Some(account) = list.iter_mut().find(|a| a.id == id) else {
            return Err(tr("compte Discord inconnu", "unknown Discord account").into());
        };
        account.on = on;
        self.save(&list).await?;
        self.list.send_replace(list);
        Ok(())
    }

    /// Off the async workers: a write may wait on SQLite's lock (#269).
    async fn save(&self, list: &[DiscordAccount]) -> Result<(), String> {
        let Some(store) = self.store.clone() else {
            return Err(tr(
                "base SQLite indisponible, réglage non enregistré",
                "SQLite database unavailable, setting not saved",
            )
            .into());
        };
        let list = list.to_vec();
        tokio::task::spawn_blocking(move || store.set_setting(KEY, &list))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn user(id: &str, name: &str) -> User {
        User::from_ready(&json!({ "data": { "user": { "id": id, "username": name } } }))
    }

    #[test]
    fn the_name_shown_is_the_display_name_or_the_username() {
        let ready = |user: Value| User::from_ready(&json!({ "evt": "READY", "data": user }));
        let named = ready(
            json!({ "user": { "id": "1", "username": "mason", "global_name": "Mason", "avatar": null } }),
        );
        assert_eq!(
            (named.name.as_str(), named.username.as_str()),
            ("Mason", "mason")
        );
        // As in Discord's documentation, then an account without a display name.
        let documented = ready(json!({ "user": { "id": "1", "username": "Mason" } }));
        assert_eq!(documented.name, "Mason");
        let unset =
            ready(json!({ "user": { "id": "1", "username": "mason", "global_name": null } }));
        assert_eq!(unset.name, "mason");
        let long = ready(json!({ "user": { "id": "1", "username": "é".repeat(500) } }));
        assert_eq!(long.name.chars().count(), MAX_NAME);
        assert_eq!(ready(json!({})), User::default());
    }

    #[test]
    fn only_the_first_account_starts_on() {
        let mut list = Vec::new();
        assert!(note(&mut list, &user("1", "me")));
        assert!(note(&mut list, &user("2", "work")));
        assert!(is_on(&list, "1"));
        assert!(!is_on(&list, "2"));
        assert!(!is_on(&list, "3"));
        // A second client signed in to an account already there.
        assert!(!note(&mut list, &user("2", "work")));
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn a_full_list_lets_go_of_accounts_turned_off_only() {
        let mut list = Vec::new();
        for id in 0..MAX_ACCOUNTS + 5 {
            assert!(note(&mut list, &user(&id.to_string(), "someone")));
        }
        assert_eq!(list.len(), MAX_ACCOUNTS);
        // The first one, turned on, stays; those after it went.
        assert!(is_on(&list, "0"));
        assert_eq!(list[1].id, "6");
        assert!(note(&mut list, &user("1", "back")));
        assert!(!is_on(&list, "1"));

        list.iter_mut().for_each(|a| a.on = true);
        let before = list.clone();
        assert!(!note(&mut list, &user("new", "someone")));
        assert_eq!(list, before);

        // Saved before the limit: brought back to it, and said to have changed even without room.
        let account = |id: usize, on| DiscordAccount {
            id: id.to_string(),
            on,
            ..DiscordAccount::default()
        };
        let mut long: Vec<_> = (0..MAX_ACCOUNTS + 5)
            .map(|id| account(id, id == 0))
            .collect();
        assert!(note(&mut long, &user("new", "someone")));
        assert_eq!(long.len(), MAX_ACCOUNTS);
        assert!(is_on(&long, "0") && long.iter().any(|a| a.id == "new"));
        let mut long: Vec<_> = (0..MAX_ACCOUNTS + 5)
            .map(|id| account(id, id != 0))
            .collect();
        assert!(note(&mut long, &user("new", "someone")));
        assert_eq!(long.len(), MAX_ACCOUNTS + 4);
        assert!(long.iter().all(|a| a.on && a.id != "new"));
    }

    #[test]
    fn a_renamed_account_keeps_its_choice() {
        let mut list = Vec::new();
        note(&mut list, &user("1", "me"));
        list[0].on = false;
        assert!(note(&mut list, &user("1", "still me")));
        assert_eq!(list[0].name, "still me");
        assert!(!list[0].on);
    }

    #[tokio::test]
    async fn the_choice_is_there_at_the_next_launch() {
        let store = Arc::new(Store::in_memory().unwrap());
        let accounts = Arc::new(Accounts::load(Some(Arc::clone(&store))));
        accounts.seen(user("1", "work")).await;
        accounts.seen(user("2", "me")).await;
        accounts.set("1", false).await.unwrap();
        accounts.set("2", true).await.unwrap();

        let next = Arc::new(Accounts::load(Some(store)));
        assert_eq!(next.list(), accounts.list());
        next.seen(user("1", "work")).await;
        assert!(!is_on(&next.list(), "1"));
        assert!(is_on(&next.list(), "2"));
    }

    #[tokio::test]
    async fn an_account_seen_as_the_presence_is_turned_off_is_kept() {
        let store = Arc::new(Store::in_memory().unwrap());
        let accounts = Arc::new(Accounts::load(Some(Arc::clone(&store))));
        let mut list = accounts.subscribe();
        // Started, then dropped before its end, like the client it comes from.
        tokio::select! {
            biased;
            () = accounts.seen(user("1", "me")) => panic!("already saved"),
            () = std::future::ready(()) => {}
        }
        let kept = list.wait_for(|list| !list.is_empty());
        let kept = tokio::time::timeout(std::time::Duration::from_secs(3), kept).await;
        assert!(kept.is_ok(), "in the database only");
        drop(kept);
        assert_eq!(Accounts::load(Some(store)).list(), accounts.list());
    }

    #[tokio::test]
    async fn a_choice_that_cannot_be_kept_is_an_error() {
        let accounts: Arc<Accounts> = Arc::default();
        accounts.seen(user("1", "me")).await;
        assert!(accounts.set("1", false).await.is_err(), "no database");
        assert!(is_on(&accounts.list(), "1"));
        assert!(accounts.set("2", true).await.is_err(), "unknown account");
        assert_eq!(accounts.list().len(), 1);
    }
}
