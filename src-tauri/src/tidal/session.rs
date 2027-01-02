//! TIDAL session: restore, sign-in, sign-out and access token refresh.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use reqwest::Url;
use tauri::async_runtime;
use tokio::sync::watch;

use super::api::{API_V1, TidalClient};
use super::auth::{self, PkceChallenge, RawAccount, Tokens};
use super::models::SessionInfo;
use super::request::Call;
use super::{Result, TidalError};

/// Margin before expiry from which the access token is refreshed.
const REFRESH_MARGIN: Duration = Duration::from_secs(60);

/// The error followed by its causes ("network: error sending request: … : handshake …"):
/// reqwest's own message says nothing of what failed underneath. The log file redacts URLs
/// on every line (#165).
fn with_causes(e: &TidalError) -> String {
    let mut text = e.to_string();
    let mut cause = match e {
        TidalError::Http(inner) => std::error::Error::source(inner),
        other => std::error::Error::source(other),
    };
    while let Some(c) = cause {
        text.push_str(": ");
        text.push_str(&c.to_string());
        cause = c.source();
    }
    text
}

pub(super) struct AuthState {
    access: String,
    expires_at: Instant,
    refresh: String,
    session: SessionInfo,
    /// `session` was read from `sessions`, not only from the token answer (#310).
    confirmed: bool,
}

impl TidalClient {
    /// Restores the session without waiting for the page to ask for it (#310): the page takes a
    /// few hundred ms to load, during which the token can already be refreshed.
    pub fn restore_at_launch(self: &Arc<Self>) {
        let client = Arc::clone(self);
        // A failure is logged there; the UI tries again.
        async_runtime::spawn(async move { client.current_session().await.map(drop) });
        let client = Arc::clone(self);
        let mut sign_ins = self.sign_ins();
        async_runtime::spawn(async move {
            // May come long after launch (offline start).
            if sign_ins.wait_for(|n| *n > 0).await.is_ok() {
                client.confirm_session().await;
            }
        });
    }

    /// Current session, restoring the stored refresh token's one as long as that was not done.
    pub async fn current_session(&self) -> Result<Option<SessionInfo>> {
        // Again if the restore it joined was dropped by a sign-out that failed: the stored session
        // is still the one to restore.
        while self.session().await.is_none() && !self.restored.load(Ordering::SeqCst) {
            self.restoring.run(self.restore()).await?;
        }
        Ok(self.session().await)
    }

    /// A session is stored, whether or not it was restored yet: the app can open on the copies it
    /// kept (#310).
    pub async fn has_stored_session(&self) -> bool {
        if self.session().await.is_some() {
            return true;
        }
        let stored = auth::blocking(auth::load_refresh_token).await;
        stored.is_ok_and(|token| token.is_some())
    }

    async fn restore(&self) -> Result<()> {
        // Read first: a sign-out sets `restored`, then changes it (`close_session`).
        let since = self.account_mark();
        // The restore that was running when this one was asked for may just have ended.
        if self.restored.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.restore_stored(since).await.inspect_err(|e| {
            // The UI retries with a backoff (gitea#252); without this line the log only showed
            // the "no TIDAL session" that followed, not why (TLS refused by a VPN exit, DNS…).
            tracing::warn!("session restore failed, retrying: {}", with_causes(e));
        })?;
        self.mark_restored(since).await;
        Ok(())
    }

    /// Not for a restore that was dropped: whoever signed in or out decides (`close_session`,
    /// `allow_restores`).
    async fn mark_restored(&self, since: u64) {
        let _auth = self.auth.read().await;
        if self.account_mark() == since {
            self.restored.store(true, Ordering::SeqCst);
        }
    }

    async fn restore_stored(&self, since: u64) -> Result<()> {
        let Some(refresh) = auth::blocking(auth::load_refresh_token).await? else {
            return Ok(());
        };
        match auth::refresh(&self.http, &self.creds, &refresh).await {
            Ok(tokens) => self.resume(tokens, refresh, since).await,
            // Refresh token revoked or expired: it is forgotten, the UI will offer to sign in.
            Err(TidalError::Auth(reason)) => {
                tracing::warn!("refresh token refused ({reason}), sign-in needed");
                // No sign-in stores its token between the comparison and the clearing.
                let _auth = self.auth.write().await;
                auth::blocking(move || auth::clear_refused_token(&refresh)).await
            }
            Err(e) => Err(e),
        }
    }

    pub fn begin_login(&self) -> Result<(PkceChallenge, Url)> {
        let challenge = PkceChallenge::new();
        let url = challenge.authorize_url(&self.creds)?;
        Ok((challenge, url))
    }

    pub async fn complete_login(
        &self,
        challenge: &PkceChallenge,
        code: &str,
    ) -> Result<SessionInfo> {
        let mut tokens = auth::exchange_code(&self.http, &self.creds, challenge, code).await?;
        let refresh = tokens
            .refresh
            .take()
            .ok_or_else(|| TidalError::Auth("no refresh token in the answer".into()))?;
        // A restore still running must not install the former session anymore, and none may start
        // from the new token before this sign-in ends.
        let retrying = !self.restored.load(Ordering::SeqCst);
        let closed = self.close_session().await;
        let opened = async {
            let session = self.read_session(&tokens.access).await?;
            self.open_session(closed, tokens, refresh, session).await
        };
        let opened = opened.await;
        // The sign-in page was trying to restore a session: the stored one may still do.
        if opened.is_err() && retrying {
            self.allow_restores(closed).await;
        }
        opened
    }

    /// Stores and installs the session of a sign-in, unless someone signed in or out since it
    /// closed the former one (`closed`): memory and the secrets manager must not end up on two
    /// accounts, hence the lock held while the token is stored (#534).
    async fn open_session(
        &self,
        closed: u64,
        tokens: Tokens,
        refresh: String,
        session: SessionInfo,
    ) -> Result<SessionInfo> {
        let mut auth = self.auth.write().await;
        if self.account_mark() != closed {
            tracing::info!("sign-in finished after another sign-in or a sign-out, dropped");
            return Err(TidalError::LoginCancelled);
        }
        // Stored last (#349): once it is, nothing can fail anymore. Otherwise the next launch
        // would restore this account on the copies kept for the former one.
        let stored = refresh.clone();
        auth::blocking(move || auth::store_refresh_token(&stored)).await?;
        // Again, at the last moment: a request of the former account, still on its way when it
        // signed out, may have filled them since (#290).
        self.forget_account();
        self.install(&mut auth, tokens, refresh, session.clone(), true);
        Ok(session)
    }

    pub async fn logout(&self) -> Result<()> {
        // Held until the token is cleared, as in `open_session`: the one a sign-in stores meanwhile
        // must not be cleared in its place (#534).
        let mut auth = self.auth.write().await;
        self.restored.store(true, Ordering::SeqCst);
        self.leave_account(&mut auth);
        let cleared = auth::blocking(auth::clear_refresh_token).await;
        if cleared.is_err() {
            // Still signed in, as the UI says: the next request restores the session.
            self.restored.store(false, Ordering::SeqCst);
        }
        cleared
    }

    /// No session anymore, and none from a restore, whether it is still running or asked for later
    /// (#310): the token stays stored for a moment, and the launch may have been without a network.
    /// Returns what `allow_restores` takes if the sign-in fails.
    async fn close_session(&self) -> u64 {
        let mut auth = self.auth.write().await;
        self.restored.store(true, Ordering::SeqCst);
        self.leave_account(&mut auth)
    }

    /// The account of `auth` is not signed in anymore: what is tied to it goes, and the answers
    /// still on their way stay out of the caches (`for_account`). Returns the new mark.
    fn leave_account(&self, auth: &mut Option<AuthState>) -> u64 {
        *auth = None;
        self.forget_account();
        self.account_changes.send_modify(|n| *n += 1);
        self.account_mark()
    }

    /// Undoes what `close_session` forbids, unless someone signed in or out since.
    async fn allow_restores(&self, closed: u64) {
        let auth = self.auth.write().await;
        if auth.is_none() && self.account_mark() == closed {
            self.restored.store(false, Ordering::SeqCst);
        }
    }

    /// To read before a request whose answer fills a cache tied to the account: `for_account`
    /// then tells whether someone signed in or out meanwhile.
    pub(crate) fn account_mark(&self) -> u64 {
        *self.account_changes.borrow()
    }

    /// Changes at each sign-in, sign-out or lost session, for what must not outlive the account
    /// (Pushkin's connection, #456).
    pub(super) fn account_changes(&self) -> watch::Receiver<u64> {
        self.account_changes.subscribe()
    }

    /// Runs `write`, which fills caches tied to the account, unless someone signed in or out since
    /// `since` (`account_mark`): the late answer of a former account stays out of the next one's
    /// (#349). Sign-ins and sign-outs hold the write lock, so none comes in between.
    pub(super) async fn for_account<T>(&self, since: u64, write: impl FnOnce() -> T) -> Option<T> {
        let _auth = self.auth.read().await;
        (self.account_mark() == since).then(write)
    }

    /// Caches tied to the account, cleared on sign-out and when the session is lost.
    fn forget_account(&self) {
        self.likes.clear();
        self.later.clear();
        self.blocks.clear();
        self.availability.clear();
        self.playlists.clear();
        self.versions.clear();
        self.hires.clear();
        self.home.clear();
        self.releases.clear();
        // Personal Rewind link (#129): another account must not open it.
        self.rewind.set(None);
    }

    /// Waits for the session to be lost along the way: TIDAL refused the refresh, the user
    /// must sign in again (gitea#259). A signal sent with no one waiting is kept for the next
    /// call.
    pub async fn session_lost(&self) {
        self.session_lost.notified().await;
    }

    /// Changes each time a session is installed: sign-in, or the stored one restored, which may
    /// come long after launch (offline start). For background tasks that wait for one (#295).
    pub fn sign_ins(&self) -> watch::Receiver<u64> {
        self.sign_ins.subscribe()
    }

    pub async fn session(&self) -> Option<SessionInfo> {
        self.auth.read().await.as_ref().map(|a| a.session.clone())
    }

    /// Installs the stored session, unless someone signed in or out since the restore started
    /// (`since`): the app can be used, so signed out of, before it ends (#310).
    async fn resume(&self, mut tokens: Tokens, mut refresh: String, since: u64) -> Result<()> {
        let known = tokens.account.take();
        let confirmed = known.is_none();
        let session = match known {
            Some(account) => account,
            None => self.read_session(&tokens.access).await?,
        };
        let mut auth = self.auth.write().await;
        if self.account_mark() != since {
            tracing::info!("session restored too late, dropped");
            return Ok(());
        }
        keep_rotated(&mut refresh, tokens.refresh.take()).await;
        self.install(&mut auth, tokens, refresh, session, confirmed);
        Ok(())
    }

    fn install(
        &self,
        auth: &mut Option<AuthState>,
        tokens: Tokens,
        refresh: String,
        session: SessionInfo,
        confirmed: bool,
    ) {
        *auth = Some(AuthState {
            access: tokens.access,
            expires_at: tokens.expires_at,
            refresh,
            session,
            confirmed,
        });
        self.sign_ins.send_modify(|n| *n += 1);
    }

    async fn read_session(&self, access: &str) -> Result<SessionInfo> {
        let raw: RawAccount = self
            .send(access, &Call::get(API_V1, "sessions", &[]))
            .await?
            .json()
            .await
            .map_err(|e| super::json_error("sessions", e))?;
        Ok(raw.into())
    }

    /// `sessions` has the last word on the country, which every request carries: read once the
    /// session taken from the token answer is already in use (#310).
    async fn confirm_session(&self) {
        let access = match self.auth.read().await.as_ref() {
            Some(auth) if !auth.confirmed => auth.access.clone(),
            _ => return,
        };
        let session = match self.read_session(&access).await {
            Ok(session) => session,
            Err(e) => {
                tracing::warn!("session not confirmed: {}", with_causes(&e));
                return;
            }
        };
        if let Some(auth) = self.auth.write().await.as_mut() {
            confirm(auth, session);
        }
    }

    /// Valid access token and country code, refreshing if it expires or if `rejected` (a
    /// token refused by a 401) is still the current token. Waits for the stored session if it is
    /// not restored yet (#310).
    pub(super) async fn credentials(&self, rejected: Option<&str>) -> Result<(String, String)> {
        self.current_session()
            .await?
            .ok_or(TidalError::NotLoggedIn)?;
        {
            let guard = self.auth.read().await;
            let state = guard.as_ref().ok_or(TidalError::NotLoggedIn)?;
            if usable(state, rejected, Instant::now()) {
                return Ok((state.access.clone(), state.session.country_code.clone()));
            }
        }
        // Not `auth` (#534): the request takes up to 15 s, during which the session is still read,
        // and can be closed.
        let _refreshing = self.refreshing.lock().await;
        let (since, refresh) = {
            let guard = self.auth.read().await;
            let state = guard.as_ref().ok_or(TidalError::NotLoggedIn)?;
            // Requests that waited for the refresh find the token already refreshed by the first
            // one: a single refresh per expiry or per 401 (gitea#148).
            if usable(state, rejected, Instant::now()) {
                return Ok((state.access.clone(), state.session.country_code.clone()));
            }
            (self.account_mark(), state.refresh.clone())
        };
        match auth::refresh(&self.http, &self.creds, &refresh).await {
            Ok(tokens) => self.refreshed(since, tokens).await,
            // Refresh token revoked or expired: otherwise the state would stay "signed in"
            // and every request would retry a refresh bound to fail (gitea#259).
            Err(TidalError::Auth(reason)) => {
                tracing::warn!("refresh refused ({reason}), sign-in needed");
                self.lose_session(since).await;
                Err(TidalError::NotLoggedIn)
            }
            Err(e) => Err(e),
        }
    }

    /// Ends the session whose refresh was refused, unless someone signed in or out since `since`.
    async fn lose_session(&self, since: u64) {
        let mut auth = self.auth.write().await;
        if self.account_mark() != since {
            return;
        }
        self.leave_account(&mut auth);
        // Under the lock: a sign-in stores its token under it too.
        if let Err(e) = auth::blocking(auth::clear_refresh_token).await {
            tracing::warn!("refresh token not cleared: {e}");
        }
        self.session_lost.notify_one();
    }

    /// Puts the new token in the session, unless someone signed in or out since `since`: the
    /// request that needed it was the former account's.
    async fn refreshed(&self, since: u64, tokens: Tokens) -> Result<(String, String)> {
        let mut auth = self.auth.write().await;
        if self.account_mark() != since {
            return Err(TidalError::NotLoggedIn);
        }
        let state = auth.as_mut().ok_or(TidalError::NotLoggedIn)?;
        keep_rotated(&mut state.refresh, tokens.refresh).await;
        state.access = tokens.access;
        state.expires_at = tokens.expires_at;
        Ok((state.access.clone(), state.session.country_code.clone()))
    }
}

/// The current token can be used: it does not expire within the margin and is not the one
/// a 401 just refused (otherwise, already replaced by another request).
fn usable(state: &AuthState, rejected: Option<&str>, now: Instant) -> bool {
    rejected != Some(state.access.as_str()) && state.expires_at > now + REFRESH_MARGIN
}

/// Applies what `sessions` answered, unless another account signed in meanwhile.
fn confirm(auth: &mut AuthState, session: SessionInfo) {
    if auth.session.user_id != session.user_id {
        return;
    }
    if auth.session.country_code != session.country_code {
        tracing::info!("the country of the session is not the one given with the token");
    }
    auth.session = session;
    auth.confirmed = true;
}

/// Keeps the refresh token returned by a refresh if it replaces the old one. TIDAL returns
/// none today (gitea#252); if it started to while invalidating the old one, the app would
/// otherwise lose its session at the next launch.
async fn keep_rotated(current: &mut String, new: Option<String>) {
    let Some(new) = new.filter(|n| n != current) else {
        return;
    };
    let to_store = new.clone();
    if let Err(e) = auth::blocking(move || auth::store_refresh_token(&to_store)).await {
        tracing::warn!("new refresh token not saved: {e}");
    }
    *current = new;
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use std::sync::atomic::Ordering;

    use super::{AuthState, confirm, usable};
    use crate::tidal::auth::{ClientCredentials, Tokens};
    use crate::tidal::models::SessionInfo;
    use crate::tidal::{TidalClient, TidalError};

    fn state(access: &str, expires_in: Duration, now: Instant) -> AuthState {
        AuthState {
            access: access.into(),
            expires_at: now + expires_in,
            refresh: "r".into(),
            session: SessionInfo {
                user_id: 1,
                country_code: "CH".into(),
            },
            confirmed: false,
        }
    }

    /// Signing out while the stored session is being restored is final (#310).
    #[tokio::test]
    async fn a_session_restored_after_a_sign_out_is_dropped() {
        let client = TidalClient::with(ClientCredentials::none()).unwrap();
        let tokens = || Tokens {
            access: "a".into(),
            expires_at: Instant::now() + Duration::from_secs(4 * 3600),
            refresh: None,
            account: Some(SessionInfo {
                user_id: 1,
                country_code: "CH".into(),
            }),
        };
        // The restore was running. (`logout` itself would erase the real token of this computer.)
        let since = client.account_mark();
        client.close_session().await;
        client.resume(tokens(), "r".into(), since).await.unwrap();
        assert!(client.session().await.is_none());
        // One asked after the sign-out does not start: it would read the token still stored.
        assert!(client.restored.load(Ordering::SeqCst));
        assert!(client.current_session().await.unwrap().is_none());

        let since = client.account_mark();
        client.resume(tokens(), "r".into(), since).await.unwrap();
        assert_eq!(client.user_id().await.unwrap(), 1);
        assert_eq!(client.credentials(None).await.unwrap().0, "a");
    }

    fn tokens(access: &str) -> Tokens {
        Tokens {
            access: access.into(),
            expires_at: Instant::now() + Duration::from_secs(4 * 3600),
            refresh: None,
            account: None,
        }
    }

    /// The session stays readable during a refresh, and a request that waited for it takes its
    /// token (#534).
    #[tokio::test]
    async fn a_refresh_does_not_hold_the_session() {
        let client = TidalClient::with(ClientCredentials::none()).unwrap();
        client.restored.store(true, Ordering::SeqCst);
        *client.auth.write().await = Some(state("old", Duration::ZERO, Instant::now()));
        let refreshing = client.refreshing.lock().await;
        let refresh = async {
            tokio::task::yield_now().await;
            assert!(client.session().await.is_some());
            let since = client.account_mark();
            let (access, country) = client.refreshed(since, tokens("new")).await.unwrap();
            assert_eq!((access.as_str(), country.as_str()), ("new", "CH"));
            drop(refreshing);
        };
        let both = async { tokio::join!(client.credentials(None), refresh).0 };
        let waited = tokio::time::timeout(Duration::from_secs(10), both).await;
        assert_eq!(waited.expect("still locked").unwrap().0, "new");
    }

    /// Neither a refresh nor a sign-in comes back after another sign-in or a sign-out (#534).
    /// Both are dropped before the secrets manager, which holds the real token of this computer.
    #[tokio::test]
    async fn what_ends_after_an_account_change_is_dropped() {
        let client = TidalClient::with(ClientCredentials::none()).unwrap();
        *client.auth.write().await = Some(state("old", Duration::ZERO, Instant::now()));
        let since = client.account_mark();
        let closed = client.close_session().await;
        let late = client.refreshed(since, tokens("new")).await;
        assert!(matches!(late, Err(TidalError::NotLoggedIn)));
        client.close_session().await;
        let session = state("a", Duration::ZERO, Instant::now()).session;
        let late = client
            .open_session(closed, tokens("new"), "r".into(), session)
            .await;
        assert!(matches!(late, Err(TidalError::LoginCancelled)));
        assert!(client.session().await.is_none());

        // The refusal of a former account's token does not end the next one's session.
        *client.auth.write().await = Some(state("next", Duration::ZERO, Instant::now()));
        client.lose_session(since).await;
        assert!(client.session().await.is_some());
    }

    /// An answer to the former account's request does not fill the caches of the next (#349).
    #[tokio::test]
    async fn a_late_answer_stays_out_of_the_next_account() {
        use crate::tidal::models::{LikeTarget, LikedIds, TrackId};

        let client = TidalClient::with(ClientCredentials::none()).unwrap();
        let since = client.account_mark();
        let fill = || client.likes.load(LikedIds::default(), None);
        assert!(client.for_account(since, fill).await.is_some());
        assert!(client.likes.get().is_some());

        client.close_session().await;
        assert!(client.for_account(since, fill).await.is_none());
        assert_eq!(client.likes.get(), None);
        let page = crate::tidal::playlist::tests::page("a", 1);
        client.restore_playlist("a", page.clone(), since).await;
        assert!(client.cached_playlist("a").is_none());

        let since = client.account_mark();
        client.restore_playlist("a", page, since).await;
        assert!(client.cached_playlist("a").is_some());
        client.for_account(since, fill).await;
        let target = LikeTarget::Track { id: TrackId(1) };
        client
            .for_account(since, || client.likes.set(&target, true))
            .await;
        assert_eq!(client.likes.get().unwrap().tracks, [TrackId(1)]);
    }

    /// A refused refresh ends the session like a sign-out: a request still on its way must not fill
    /// the caches again (#456).
    #[tokio::test]
    async fn a_lost_session_is_an_account_change() {
        use crate::tidal::models::LikedIds;

        let client = TidalClient::with(ClientCredentials::none()).unwrap();
        let mut changes = client.account_changes();
        let since = client.account_mark();
        let mut auth = client.auth.write().await;
        *auth = Some(state("a", Duration::ZERO, Instant::now()));
        client.leave_account(&mut auth);
        assert!(auth.is_none());
        drop(auth);
        let fill = || client.likes.load(LikedIds::default(), None);
        assert!(client.for_account(since, fill).await.is_none());
        assert_eq!(client.likes.get(), None);
        assert!(changes.has_changed().unwrap());
        assert_eq!(*changes.borrow_and_update(), client.account_mark());
    }

    /// A sign-out that fails leaves the stored session to restore, unless another change followed
    /// (#310).
    #[tokio::test]
    async fn a_failed_sign_out_lets_the_session_be_restored() {
        let client = TidalClient::with(ClientCredentials::none()).unwrap();
        let restored = || client.restored.load(Ordering::SeqCst);
        let since = client.account_mark();
        let closed = client.close_session().await;
        assert!(restored());
        client.allow_restores(closed).await;
        assert!(!restored());
        // The restore it interrupted ends: dropped, so there is still one to do.
        client.mark_restored(since).await;
        assert!(!restored());
        client.mark_restored(closed).await;
        assert!(restored());

        let first = client.close_session().await;
        client.close_session().await;
        client.allow_restores(first).await;
        assert!(restored());
    }

    /// `sessions` corrects the country given with the token, for the same account only (#310).
    #[test]
    fn sessions_has_the_last_word_on_the_country() {
        let mut auth = state("a", Duration::from_secs(4 * 3600), Instant::now());
        let read = |user_id, country: &str| SessionInfo {
            user_id,
            country_code: country.into(),
        };
        confirm(&mut auth, read(2, "FR"));
        assert_eq!(auth.session.country_code, "CH");
        assert!(!auth.confirmed);
        confirm(&mut auth, read(1, "FR"));
        assert_eq!(auth.session.country_code, "FR");
        assert!(auth.confirmed);
    }

    /// A request that waited for the lock reuses the token another one refreshed (gitea#148).
    #[test]
    fn a_refreshed_token_is_reused() {
        let now = Instant::now();
        let fresh = state("new", Duration::from_secs(4 * 3600), now);
        assert!(usable(&fresh, None, now));
        // 401 on the old token, already replaced: no new refresh.
        assert!(usable(&fresh, Some("old"), now));
        // 401 on the current token: it must be refreshed.
        assert!(!usable(&fresh, Some("new"), now));
        // Expired or within the 60 s margin: it must be refreshed.
        assert!(!usable(
            &state("new", Duration::from_secs(30), now),
            None,
            now
        ));
    }
}
