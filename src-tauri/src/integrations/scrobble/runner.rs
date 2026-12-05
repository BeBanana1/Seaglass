//! Shared scrobbling runner: keyring persistence, SQLite queue drain, exponential backoff,
//! batch-failure isolation, and refused/stopped session handling.

use std::future::Future;
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Notify, watch};

use super::SendError;
use crate::store::Store;
use crate::tidal::models::Track;

const KEYRING_SERVICE: &str = "seaglass";
const MIN_BACKOFF: Duration = Duration::from_secs(30);
const MAX_BACKOFF: Duration = Duration::from_secs(30 * 60);

pub(crate) trait Backend: Send + Sync + 'static {
    const SERVICE: &'static str;
    const KEYRING_USER: &'static str;
    const NAME: &'static str;
    const BATCH: usize;

    /// Secret kept in the keyring (`Debug` deliberately omitted).
    type Secret: Clone + PartialEq + Eq + Send + Sync + 'static;

    fn parse_secret(raw: &str) -> Option<Self::Secret>;
    fn secret_str(secret: &Self::Secret) -> &str;
    fn serialize_listen(track: &Track, started_at: i64) -> Option<String>;
    fn is_expired(_payload: &str, _now_secs: i64) -> bool {
        false
    }
    fn refused_toast() -> &'static str;

    fn send_now_playing(
        client: &reqwest::Client,
        secret: &Self::Secret,
        track: &Track,
    ) -> impl Future<Output = Result<(), SendError>> + Send;

    fn send_batch(
        client: &reqwest::Client,
        secret: &Self::Secret,
        payloads: Vec<String>,
    ) -> impl Future<Output = Result<(), SendError>> + Send;
}

/// Connected account. No `Debug`: the secret appears in no log.
#[derive(Clone)]
struct Account<S> {
    secret: S,
    user: String,
    /// Service refused the secret on a submission (revoked since).
    refused: bool,
    /// Service refused the build's API credentials (10/13/26): submission paused, queue kept.
    stopped: bool,
}

pub(crate) struct AccountState {
    pub user: Option<String>,
    pub refused: bool,
    pub stopped: bool,
    pub pending: u32,
}

/// Form kept in the keyring.
#[derive(Serialize, Deserialize)]
struct Saved {
    token: String,
    user: String,
}

pub(crate) struct Channel<B: Backend> {
    account: watch::Sender<Option<Account<B::Secret>>>,
    wake: Notify,
    store: OnceLock<Arc<Store>>,
    app: OnceLock<AppHandle>,
    _backend: PhantomData<B>,
}

impl<B: Backend> Channel<B> {
    pub fn new() -> Self {
        Self {
            account: watch::Sender::new(None),
            wake: Notify::new(),
            store: OnceLock::new(),
            app: OnceLock::new(),
            _backend: PhantomData,
        }
    }

    /// Loads the stored account and starts the submission task. After the Android keystore is
    /// installed.
    pub fn start(&'static self, app: AppHandle, store: Option<Arc<Store>>) {
        let _ = self.app.set(app);
        let Some(store) = store else { return };
        let _ = self.store.set(Arc::clone(&store));
        tauri::async_runtime::spawn(async move {
            match blocking(load::<B>).await {
                Ok(account) => {
                    self.account.send_replace(account);
                }
                Err(e) => {
                    tracing::warn!("{}: unreadable account in the keyring: {e}", B::NAME);
                }
            }
            self.run(store).await;
        });
    }

    pub fn has_store(&self) -> bool {
        self.store.get().is_some()
    }

    /// Announces the start of a track without queuing it or waiting for the reply.
    pub fn now_playing(&'static self, track: &Track) {
        let Some(secret) = self.active_secret() else {
            return;
        };
        let track = track.clone();
        tauri::async_runtime::spawn(async move {
            let Ok(client) = super::http_client() else {
                return;
            };
            match B::send_now_playing(&client, &secret, &track).await {
                Ok(()) | Err(SendError::Retry(_)) | Err(SendError::Rejected) => {}
                Err(SendError::Unauthorized) => self.refuse(&secret),
                Err(SendError::Stopped) => self.stop(&secret),
            }
        });
    }

    /// Queues a counted listen (`started_at` in Unix seconds). Blocking (SQLite): called from
    /// `spawn_blocking`. Nothing is kept without an account.
    pub fn listened(&self, store: &Store, track: &Track, started_at: i64) {
        if self.account.borrow().is_none() {
            return;
        }
        let Some(payload) = B::serialize_listen(track, started_at) else {
            return;
        };
        match store.queue_scrobble(B::SERVICE, &payload) {
            Ok(()) => self.wake.notify_one(),
            Err(e) => tracing::warn!("{}: listen not queued: {e}", B::NAME),
        }
    }

    pub async fn account_state(&self) -> AccountState {
        let (user, refused, stopped) = match &*self.account.borrow() {
            Some(a) => (Some(a.user.clone()), a.refused, a.stopped),
            None => (None, false, false),
        };
        let pending = match self.store.get().cloned() {
            Some(store) if user.is_some() => {
                blocking(move || store.scrobble_count(B::SERVICE).map_err(err))
                    .await
                    .unwrap_or(0)
            }
            _ => 0,
        };
        AccountState {
            user,
            refused,
            stopped,
            pending,
        }
    }

    pub async fn save_account(&self, secret: B::Secret, user: String) -> Result<(), String> {
        let prev_user = self.account.borrow().as_ref().map(|a| a.user.clone());
        if let Some(prev) = prev_user
            && !prev.eq_ignore_ascii_case(&user)
            && let Some(store) = self.store.get().cloned()
        {
            blocking(move || store.clear_scrobbles(B::SERVICE).map_err(err)).await?;
        }
        let saved = Saved {
            token: B::secret_str(&secret).to_owned(),
            user: user.clone(),
        };
        blocking(move || {
            let json = serde_json::to_string(&saved).map_err(err)?;
            entry::<B>()?.set_password(&json).map_err(err)
        })
        .await?;
        tracing::info!("{} connected", B::NAME);
        self.account.send_replace(Some(Account {
            secret,
            user,
            refused: false,
            stopped: false,
        }));
        self.wake.notify_one();
        Ok(())
    }

    /// Forgets the credentials and empties this service's queue so pending listens will not go
    /// to another account connected afterwards.
    pub async fn disconnect(&self) -> Result<(), String> {
        blocking(|| match entry::<B>()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(err(e)),
        })
        .await?;
        self.account.send_replace(None);
        if let Some(store) = self.store.get().cloned() {
            blocking(move || store.clear_scrobbles(B::SERVICE).map_err(err)).await?;
        }
        tracing::info!("{} disconnected", B::NAME);
        Ok(())
    }

    fn active_secret(&self) -> Option<B::Secret> {
        self.account
            .borrow()
            .as_ref()
            .filter(|a| !a.refused && !a.stopped)
            .map(|a| a.secret.clone())
    }

    /// The secret was refused; no effect if the user reconnected since.
    fn refuse(&self, secret: &B::Secret) {
        let changed = self.account.send_if_modified(|account| match account {
            Some(a) if a.secret == *secret && !a.refused => {
                a.refused = true;
                true
            }
            _ => false,
        });
        if !changed {
            return;
        }
        tracing::warn!("{}: credentials refused, submission suspended", B::NAME);
        if let Some(app) = self.app.get() {
            #[derive(Clone, Serialize)]
            struct Toast {
                level: &'static str,
                message: &'static str,
            }
            let _ = app.emit(
                "toast",
                Toast {
                    level: "error",
                    message: B::refused_toast(),
                },
            );
        }
    }

    /// Build API credentials refused: keep the queue and pause sending until an account change
    /// (disconnect or reconnect) or restart.
    fn stop(&self, secret: &B::Secret) {
        let changed = self.account.send_if_modified(|account| match account {
            Some(a) if a.secret == *secret && !a.stopped => {
                a.stopped = true;
                true
            }
            _ => false,
        });
        if changed {
            tracing::error!(
                "{}: invalid or suspended API credentials, submission paused",
                B::NAME
            );
        }
    }

    async fn run(&self, store: Arc<Store>) {
        let client = match super::http_client() {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("{}: HTTP client unavailable: {e}", B::NAME);
                return;
            }
        };
        let mut account = self.account.subscribe();
        let mut batch = BatchSizing::new(B::BATCH);
        let mut backoff = MIN_BACKOFF;
        loop {
            let secret = account
                .borrow_and_update()
                .as_ref()
                .filter(|a| !a.refused && !a.stopped)
                .map(|a| a.secret.clone());
            let Some(secret) = secret else {
                if account.changed().await.is_err() {
                    return;
                }
                continue;
            };
            let read = Arc::clone(&store);
            let limit = batch.size();
            let pending = match blocking(move || {
                read.pending_scrobbles(B::SERVICE, limit).map_err(err)
            })
            .await
            {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("{}: unreadable queue: {e}", B::NAME);
                    tokio::time::sleep(MAX_BACKOFF).await;
                    continue;
                }
            };
            if pending.is_empty() {
                tokio::select! {
                    () = self.wake.notified() => {}
                    changed = account.changed() => if changed.is_err() { return },
                }
                continue;
            }
            let now = now_secs();
            let mut expired_ids = Vec::new();
            let mut ids = Vec::new();
            let mut payloads = Vec::new();
            for item in pending {
                if B::is_expired(&item.listen, now) {
                    expired_ids.push(item.id);
                } else {
                    ids.push(item.id);
                    payloads.push(item.listen);
                }
            }
            if !expired_ids.is_empty() {
                tracing::info!(
                    "{}: dropped {} expired scrobble(s)",
                    B::NAME,
                    expired_ids.len()
                );
                let _ = drop_sent(&store, B::NAME, expired_ids).await;
            }
            if payloads.is_empty() {
                continue;
            }
            let sent_len = ids.len();
            match B::send_batch(&client, &secret, payloads).await {
                Ok(()) => {
                    batch.on_ok(sent_len);
                    backoff = MIN_BACKOFF;
                    let same_account = account
                        .borrow()
                        .as_ref()
                        .is_some_and(|a| a.secret == secret);
                    if same_account && !drop_sent(&store, B::NAME, ids).await {
                        backoff = wait_backoff(&mut account, None, backoff).await;
                    }
                }
                Err(SendError::Retry(wait)) => {
                    backoff = wait_backoff(&mut account, wait, backoff).await;
                }
                Err(SendError::Unauthorized) => self.refuse(&secret),
                Err(SendError::Rejected) => {
                    if batch.on_rejected(sent_len) {
                        tracing::warn!("{}: listen refused, removed from the queue", B::NAME);
                        let same_account = account
                            .borrow()
                            .as_ref()
                            .is_some_and(|a| a.secret == secret);
                        if same_account && !drop_sent(&store, B::NAME, ids).await {
                            backoff = wait_backoff(&mut account, None, backoff).await;
                        }
                    }
                }
                Err(SendError::Stopped) => self.stop(&secret),
            }
        }
    }
}

/// Keeps batch size at `1` while isolating a faulty entry from a rejected batch instead of
/// bouncing back to `max` on the very first valid entry.
struct BatchSizing {
    max: usize,
    size: usize,
    isolating: usize,
}

impl BatchSizing {
    fn new(max: usize) -> Self {
        Self {
            max,
            size: max,
            isolating: 0,
        }
    }

    fn size(&self) -> usize {
        self.size
    }

    fn on_ok(&mut self, sent_len: usize) {
        if self.isolating > 0 {
            self.isolating = self.isolating.saturating_sub(sent_len);
            if self.isolating == 0 {
                self.size = self.max;
            }
        }
    }

    /// Returns `true` when the rejected payload was already a single entry and should be dropped.
    fn on_rejected(&mut self, sent_len: usize) -> bool {
        if sent_len > 1 {
            self.size = 1;
            self.isolating = sent_len;
            false
        } else {
            self.isolating = 0;
            self.size = self.max;
            true
        }
    }
}

fn clamp_delay(wait: Option<Duration>, backoff: Duration) -> Duration {
    wait.unwrap_or(backoff)
        .clamp(Duration::from_secs(1), MAX_BACKOFF)
}

async fn wait_backoff<T>(
    account: &mut watch::Receiver<T>,
    wait: Option<Duration>,
    backoff: Duration,
) -> Duration {
    let delay = clamp_delay(wait, backoff);
    let next = (backoff * 2).min(MAX_BACKOFF);
    tokio::select! {
        () = tokio::time::sleep(delay) => {}
        _ = account.changed() => {}
    }
    next
}

async fn drop_sent(store: &Arc<Store>, name: &'static str, ids: Vec<i64>) -> bool {
    let store = Arc::clone(store);
    match blocking(move || store.drop_scrobbles(&ids).map_err(err)).await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("{name}: sent listens not removed: {e}");
            false
        }
    }
}

fn load<B: Backend>() -> Result<Option<Account<B::Secret>>, String> {
    let json = match entry::<B>()?.get_password() {
        Ok(json) => json,
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(err(e)),
    };
    let Ok(saved) = serde_json::from_str::<Saved>(&json) else {
        return Ok(None);
    };
    Ok(B::parse_secret(&saved.token).map(|secret| Account {
        secret,
        user: saved.user,
        refused: false,
        stopped: false,
    }))
}

fn entry<B: Backend>() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, B::KEYRING_USER).map_err(err)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_sizing_stays_at_one_until_faulty_entry_is_dropped() {
        let mut sizing = BatchSizing::new(50);
        assert_eq!(sizing.size(), 50);

        // Batch of 50 rejected: drops to 1 for up to 50 entries.
        assert!(!sizing.on_rejected(50));
        assert_eq!(sizing.size(), 1);

        // Preceding valid entries do not restore batch size early.
        for _ in 0..39 {
            sizing.on_ok(1);
            assert_eq!(sizing.size(), 1);
        }

        // Faulty entry at index 39 is rejected and dropped, restoring full batch size.
        assert!(sizing.on_rejected(1));
        assert_eq!(sizing.size(), 50);
    }

    #[test]
    fn batch_sizing_restores_after_isolated_window_if_all_succeed() {
        let mut sizing = BatchSizing::new(50);
        assert!(!sizing.on_rejected(3));
        assert_eq!(sizing.size(), 1);
        sizing.on_ok(1);
        sizing.on_ok(1);
        assert_eq!(sizing.size(), 1);
        sizing.on_ok(1);
        assert_eq!(sizing.size(), 50);
    }

    #[test]
    fn retry_delay_clamps_between_one_second_and_max_backoff() {
        let b = Duration::from_secs(60);
        assert_eq!(clamp_delay(None, b), b);
        assert_eq!(clamp_delay(Some(Duration::ZERO), b), Duration::from_secs(1));
        assert_eq!(
            clamp_delay(Some(Duration::from_secs(999_999)), b),
            MAX_BACKOFF
        );
    }
}
