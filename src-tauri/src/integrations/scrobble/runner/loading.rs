//! Reading the scrobbling account kept in the keyring at launch. On Linux mostly, the keyring
//! can be locked then: read once, it used to leave scrobbling off for the whole session, and
//! the listens made meanwhile were lost (#295).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::watch;

use super::{Account, Backend, Channel, blocking, credentials, err};

/// New attempts after a failure, on top of the one at each sign-in. Few of them: each may show
/// the system's unlock prompt.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];

/// What the keyring has said so far. Apart from `Channel`, whose `AppHandle` cannot be linked
/// into the unit tests on Windows.
#[derive(Default)]
pub(super) struct Loading {
    /// Whether there is an account is not known yet.
    unknown: AtomicBool,
    /// Listens were queued meanwhile.
    queued_early: AtomicBool,
}

impl Loading {
    pub(super) fn begin(&self) {
        self.unknown.store(true, Ordering::Release);
    }

    /// The user connected or removed an account: that settles it.
    pub(super) fn settle(&self) {
        self.unknown.store(false, Ordering::Release);
    }

    /// Whether a listen counted now is queued: an account is `connected`, or there may be one.
    pub(super) fn takes_listens(&self, connected: bool) -> bool {
        if connected {
            return true;
        }
        let unknown = self.unknown.load(Ordering::Acquire);
        if unknown {
            self.queued_early.store(true, Ordering::Release);
        }
        unknown
    }

    /// The keyring answered: `saved` becomes the account, unless the user settled it meanwhile.
    /// `true` if the listens queued early must go: there is no account after all, and nothing is
    /// kept for one connected later.
    fn adopt<S>(
        &self,
        account: &watch::Sender<Option<Account<S>>>,
        saved: Option<(S, String)>,
    ) -> bool {
        if !self.unknown.swap(false, Ordering::AcqRel) {
            return false;
        }
        let Some((secret, user)) = saved else {
            return self.queued_early.load(Ordering::Acquire);
        };
        account.send_if_modified(|current| {
            let none = current.is_none();
            if none {
                *current = Some(Account {
                    secret,
                    user,
                    refused: false,
                    stopped: false,
                });
            }
            none
        });
        false
    }
}

impl<B: Backend> Channel<B> {
    /// Reads the stored account; if the keyring cannot be read, again when a TIDAL session is
    /// installed (`sign_ins`: its token comes from the same keyring) and after `RETRIES`.
    pub(super) async fn load_account(&self, mut sign_ins: watch::Receiver<u64>) {
        let mut retries = RETRIES.into_iter();
        loop {
            sign_ins.mark_unchanged();
            match blocking(credentials::load::<B>).await {
                Ok(saved) => {
                    if self.loading.adopt(&self.account, saved) {
                        self.drop_early_listens().await;
                    }
                    return;
                }
                Err(e) => tracing::warn!("{}: unreadable account in the keyring: {e}", B::NAME),
            }
            match retries.next() {
                Some(delay) => tokio::select! {
                    () = tokio::time::sleep(delay) => {}
                    signed_in = sign_ins.changed() => if signed_in.is_err() { return },
                },
                None => {
                    if sign_ins.changed().await.is_err() {
                        return;
                    }
                }
            }
            if !self.loading.unknown.load(Ordering::Acquire) {
                return;
            }
        }
    }

    async fn drop_early_listens(&self) {
        let Some(store) = self.store.get().cloned() else {
            return;
        };
        if let Err(e) = blocking(move || store.clear_scrobbles(B::SERVICE).map_err(err)).await {
            tracing::warn!("{}: early listens not removed: {e}", B::NAME);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Slot = watch::Sender<Option<Account<&'static str>>>;

    fn loading() -> (Loading, Slot) {
        let loading = Loading::default();
        assert!(!loading.takes_listens(false), "not started");
        loading.begin();
        (loading, Slot::new(None))
    }

    fn user(account: &Slot) -> Option<String> {
        account.borrow().as_ref().map(|a| a.user.clone())
    }

    #[test]
    fn early_listens_wait_for_an_account_found_late() {
        let (loading, account) = loading();
        assert!(loading.takes_listens(false));
        assert!(!loading.adopt(&account, Some(("s", "ann".into()))));
        assert_eq!(user(&account).as_deref(), Some("ann"));
    }

    #[test]
    fn early_listens_go_if_there_is_no_account() {
        let (loading, account) = loading();
        assert!(loading.takes_listens(false));
        assert!(loading.adopt(&account, None));
        assert!(!loading.takes_listens(false));
        // None queued meanwhile: the queue of an earlier session is left alone.
        let (loading, account) = self::loading();
        assert!(!loading.adopt(&account, None));
    }

    #[test]
    fn what_the_user_did_meanwhile_stands() {
        // Removed.
        let (loading, account) = loading();
        loading.settle();
        assert!(!loading.adopt(&account, Some(("old", "ann".into()))));
        assert_eq!(user(&account), None);
        // Connected, just before it is settled.
        let (loading, account) = self::loading();
        account.send_replace(Some(Account {
            secret: "new",
            user: "bob".into(),
            refused: false,
            stopped: false,
        }));
        assert!(!loading.adopt(&account, Some(("old", "ann".into()))));
        assert_eq!(user(&account).as_deref(), Some("bob"));
    }
}
