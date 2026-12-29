//! What the connection listens to besides the server: the player, and the account it is made under
//! (#456). A socket belongs to the account that opened it: once someone signs in or out, a
//! `USER_ACTION` on it would pause the devices of the former account, and theirs would pause ours.

use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use super::Playback;
use super::lifecycle::Lifecycle;
use crate::tidal::TidalClient;

/// What came in; `Follow::life` already knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Heard {
    Playback(Playback),
    /// Someone signed in or out, or the session was lost.
    AccountChanged,
    /// A session was opened.
    SignedIn,
}

/// Why `Follow::wait` ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Waited {
    /// The delay is over, or the user started playback.
    Over,
    /// Another session, or none anymore: what failed until now says nothing of it.
    OtherSession,
    /// The player is gone.
    Shutdown,
}

pub(super) struct Follow {
    pub life: Lifecycle,
    control: mpsc::UnboundedReceiver<Playback>,
    accounts: watch::Receiver<u64>,
    sign_ins: watch::Receiver<u64>,
}

impl Follow {
    pub(super) fn new(tidal: &TidalClient, control: mpsc::UnboundedReceiver<Playback>) -> Self {
        Self::with(control, tidal.account_changes(), tidal.sign_ins())
    }

    fn with(
        control: mpsc::UnboundedReceiver<Playback>,
        accounts: watch::Receiver<u64>,
        sign_ins: watch::Receiver<u64>,
    ) -> Self {
        Self {
            life: Lifecycle::default(),
            control,
            accounts,
            sign_ins,
        }
    }

    /// Next thing to know; `None` once the player is gone. Nothing is lost if it is dropped while
    /// waiting.
    pub(super) async fn next(&mut self) -> Option<Heard> {
        tokio::select! {
            // In this order: a Play sent after the account changed is the next account's, and a
            // session opened since then is the one to connect under.
            biased;
            Ok(()) = self.accounts.changed() => {
                self.life.account_changed();
                Some(Heard::AccountChanged)
            }
            playback = self.control.recv() => {
                let playback = playback?;
                self.life.on(playback, Instant::now());
                Some(Heard::Playback(playback))
            }
            Ok(()) = self.sign_ins.changed() => {
                self.life.signed_in();
                Some(Heard::SignedIn)
            }
        }
    }

    /// Whether the account changed since it was last looked at, without waiting.
    pub(super) fn account_changed(&mut self) -> bool {
        let changed = self.accounts.has_changed().unwrap_or(false);
        if changed {
            self.accounts.mark_unchanged();
            self.life.account_changed();
        }
        changed
    }

    /// Waits `delay` before a new connection. The user starting playback cuts it short: the other
    /// device must hear of it now, not in a minute (#290). So does another account, since there is
    /// nothing left to connect for, and a session opened meanwhile, as when the stored one is
    /// restored after an offline launch (#456).
    pub(super) async fn wait(&mut self, delay: Duration) -> Waited {
        let deadline = Instant::now() + delay;
        loop {
            tokio::select! {
                () = tokio::time::sleep_until(deadline) => return Waited::Over,
                heard = self.next() => match heard {
                    Some(Heard::Playback(Playback::Claim)) => return Waited::Over,
                    Some(Heard::AccountChanged | Heard::SignedIn) => return Waited::OtherSession,
                    Some(Heard::Playback(_)) => {}
                    None => return Waited::Shutdown,
                },
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(100);
    const LONG: Duration = Duration::from_secs(60);

    /// The other ends of a `Follow`.
    pub(in crate::tidal::pushkin) struct Ends {
        pub player: mpsc::UnboundedSender<Playback>,
        accounts: watch::Sender<u64>,
        sign_ins: watch::Sender<u64>,
    }

    impl Ends {
        pub fn change_account(&self) {
            self.accounts.send_modify(|n| *n += 1);
        }

        fn sign_in(&self) {
            self.sign_ins.send_modify(|n| *n += 1);
        }
    }

    pub(in crate::tidal::pushkin) fn follow() -> (Follow, Ends) {
        let (player, control) = mpsc::unbounded_channel();
        let ends = Ends {
            player,
            accounts: watch::Sender::new(0),
            sign_ins: watch::Sender::new(0),
        };
        let (accounts, sign_ins) = (ends.accounts.subscribe(), ends.sign_ins.subscribe());
        (Follow::with(control, accounts, sign_ins), ends)
    }

    #[tokio::test]
    async fn starting_playback_cuts_the_wait() {
        let (mut follow, ends) = follow();
        ends.player.send(Playback::Playing).unwrap();
        assert!(
            tokio::time::timeout(SHORT, follow.wait(LONG))
                .await
                .is_err()
        );
        ends.player.send(Playback::Claim).unwrap();
        let waited = tokio::time::timeout(SHORT, follow.wait(LONG)).await;
        assert_eq!(waited, Ok(Waited::Over));
        assert!(follow.life.take_claim(Instant::now()));
        drop(ends);
        assert_eq!(follow.wait(LONG).await, Waited::Shutdown);
    }

    /// Launched offline: the stored session is restored while the connection waits to be tried
    /// again, and the track that plays is listened to at once.
    #[tokio::test]
    async fn a_session_opened_cuts_the_wait() {
        let (mut follow, ends) = follow();
        ends.player.send(Playback::Playing).unwrap();
        follow.next().await;
        ends.sign_in();
        let waited = tokio::time::timeout(SHORT, follow.wait(LONG)).await;
        assert_eq!(waited, Ok(Waited::OtherSession));
        assert!(follow.life.wanted(Instant::now()));
        // Once only: the next failure waits for its whole delay.
        assert!(
            tokio::time::timeout(SHORT, follow.wait(LONG))
                .await
                .is_err()
        );
    }

    /// A Play that could not be sent yet does not pause the devices of the next account.
    #[tokio::test]
    async fn a_play_of_the_former_account_is_dropped() {
        let (mut follow, ends) = follow();
        ends.player.send(Playback::Claim).unwrap();
        assert_eq!(follow.next().await, Some(Heard::Playback(Playback::Claim)));
        ends.change_account();
        let waited = tokio::time::timeout(SHORT, follow.wait(LONG)).await;
        assert_eq!(waited, Ok(Waited::OtherSession));
        assert!(!follow.life.wanted(Instant::now()));
        assert!(!follow.life.take_claim(Instant::now()));
    }

    #[tokio::test]
    async fn a_play_of_the_next_account_is_kept() {
        let (mut follow, ends) = follow();
        // All of it before the task runs again.
        ends.change_account();
        ends.sign_in();
        ends.player.send(Playback::Claim).unwrap();
        assert_eq!(follow.next().await, Some(Heard::AccountChanged));
        assert_eq!(follow.next().await, Some(Heard::Playback(Playback::Claim)));
        assert!(follow.life.wanted(Instant::now()));
        assert!(follow.life.take_claim(Instant::now()));
    }

    /// The same account signed in again while its track went on: listened to, without pausing the
    /// other devices, since nobody pressed Play.
    #[tokio::test]
    async fn playback_that_goes_on_is_listened_to_after_a_sign_in() {
        let (mut follow, ends) = follow();
        ends.player.send(Playback::Playing).unwrap();
        follow.next().await;
        ends.change_account();
        assert!(follow.account_changed());
        assert!(!follow.account_changed(), "only once");
        assert!(!follow.life.wanted(Instant::now()));
        ends.sign_in();
        assert_eq!(follow.next().await, Some(Heard::SignedIn));
        assert!(follow.life.wanted(Instant::now()));
        assert!(!follow.life.take_claim(Instant::now()));
    }
}
