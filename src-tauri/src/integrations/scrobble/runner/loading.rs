//! Reading the scrobbling account kept in the keyring at launch. On Linux mostly, the keyring
//! can be locked then: read once, it used to leave scrobbling off for the whole session, and
//! the listens made meanwhile were lost (#295).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::watch;

use super::{Account, Backend, Channel, blocking, leaving};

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
    unknown: watch::Sender<bool>,
    /// Every new attempt failed: no keyring on this system, or locked for good. There may still be
    /// an account, but listens are no longer kept for it (#352): the queue would only grow.
    given_up: AtomicBool,
}

impl Loading {
    pub(super) fn begin(&self) {
        self.unknown.send_replace(true);
    }

    /// The user connected or removed an account: that settles it.
    pub(super) fn settle(&self) {
        self.unknown.send_replace(false);
    }

    pub(super) fn is_unknown(&self) -> bool {
        *self.unknown.borrow()
    }

    /// Whether a listen counted now is queued: an account is `connected`, or there may be one.
    pub(super) fn takes_listens(&self, connected: bool) -> bool {
        connected || (self.is_unknown() && !self.given_up.load(Ordering::Relaxed))
    }

    /// The keyring answered: `saved` becomes the account, unless the user settled it meanwhile.
    /// `true` if there is no account: the queue must go, whatever session filled it (the app may
    /// have closed before the keyring answered), so that nothing waits for one connected later.
    fn adopt<S>(
        &self,
        account: &watch::Sender<Option<Account<S>>>,
        saved: Option<(S, String)>,
    ) -> bool {
        if !self.unknown.send_replace(false) {
            return false;
        }
        let Some((secret, user)) = saved else {
            return true;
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

    /// Waits for the next time to read the keyring: the first of `delays`, then removed from
    /// them, or a session installed before that, which leaves it for later. Without any left, only a
    /// session is waited for, and listens are no longer kept. `false` if the user settled it
    /// meanwhile.
    async fn next_attempt(
        &self,
        delays: &mut &[Duration],
        sign_ins: &mut watch::Receiver<u64>,
    ) -> bool {
        let mut unknown = self.unknown.subscribe();
        let settled = async {
            let _ = unknown.wait_for(|unknown| !unknown).await;
        };
        let next = delays.split_first();
        if next.is_none() {
            self.given_up.store(true, Ordering::Relaxed);
        }
        let timer = async {
            match next {
                Some((delay, _)) => tokio::time::sleep(*delay).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            () = settled => false,
            signed_in = sign_ins.changed() => signed_in.is_ok(),
            () = timer => {
                *delays = next.map_or(&[], |(_, later)| later);
                true
            }
        }
    }
}

impl<B: Backend> Channel<B> {
    /// Reads the stored account; if the keyring cannot be read, again when a TIDAL session is
    /// installed (`sign_ins`: its token comes from the same keyring) and after `RETRIES`.
    pub(super) async fn load_account(&self, mut sign_ins: watch::Receiver<u64>) {
        let mut delays = &RETRIES[..];
        loop {
            sign_ins.mark_unchanged();
            {
                // Until the queue is emptied: an account connected meanwhile would lose its first
                // listens (#352).
                let _turn = self.changing.lock().await;
                if !self.loading.is_unknown() {
                    return;
                }
                let store = self.store.get().cloned();
                match blocking(move || leaving::load::<B>(store.as_deref())).await {
                    Ok(saved) => {
                        if self.loading.adopt(&self.account, saved)
                            && let Err(e) = self.clear_queue().await
                        {
                            tracing::warn!(
                                "{}: listens without an account not removed: {e}",
                                B::NAME
                            );
                        }
                        return;
                    }
                    Err(e) => tracing::warn!("{}: unreadable account in the keyring: {e}", B::NAME),
                }
            }
            if !self.loading.next_attempt(&mut delays, &mut sign_ins).await {
                return;
            }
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
    fn the_queue_goes_if_there_is_no_account() {
        // Even with nothing queued in this session: an earlier one may have closed before the
        // keyring answered.
        let (loading, account) = loading();
        assert!(loading.adopt(&account, None));
        assert!(!loading.takes_listens(false));
        assert!(!loading.adopt(&account, None), "already settled");
    }

    #[tokio::test]
    async fn a_sign_in_leaves_the_next_delay_for_later() {
        let (loading, _account) = loading();
        let sender = watch::Sender::new(0);
        let mut sign_ins = sender.subscribe();
        let schedule = [Duration::ZERO, Duration::from_secs(60)];
        let mut delays = &schedule[..];
        assert!(loading.next_attempt(&mut delays, &mut sign_ins).await);
        assert_eq!(delays, &schedule[1..], "the first delay is over");
        sender.send_modify(|n| *n += 1);
        assert!(loading.next_attempt(&mut delays, &mut sign_ins).await);
        assert_eq!(delays, &schedule[1..], "a sign-in does not count");
        // Settled by the user: no need to wait any longer.
        let (again, ()) = tokio::join!(loading.next_attempt(&mut delays, &mut sign_ins), async {
            loading.settle();
        });
        assert!(!again);
    }

    #[tokio::test]
    async fn listens_are_no_longer_kept_once_every_attempt_failed() {
        let (loading, account) = loading();
        let sender = watch::Sender::new(0);
        let mut sign_ins = sender.subscribe();
        let mut delays = &[Duration::ZERO][..];
        assert!(loading.next_attempt(&mut delays, &mut sign_ins).await);
        assert!(loading.takes_listens(false), "one attempt is under way");
        sender.send_modify(|n| *n += 1);
        assert!(loading.next_attempt(&mut delays, &mut sign_ins).await);
        assert!(!loading.takes_listens(false));
        // Still not known: a later sign-in may read the account, which then takes listens.
        assert!(loading.is_unknown());
        assert!(!loading.adopt(&account, Some(("s", "ann".into()))));
        assert!(loading.takes_listens(account.borrow().is_some()));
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
