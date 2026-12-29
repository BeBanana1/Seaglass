//! Scrobbling to Last.fm (#154), optional, desktop and Android.
//!
//! Uses Last.fm's desktop authentication flow (`auth.getToken` → system browser →
//! `auth.getSession`) with `LASTFM_API_KEY` / `LASTFM_API_SECRET` embedded at build time (or
//! overridden at launch). When either credential is absent, the integration stays off and its
//! Settings section is hidden.

mod api;
mod payload;

use std::sync::{Arc, LazyLock, Mutex};

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::watch;

use super::SendError;
use super::runner::{Backend, Channel};
use crate::i18n::tr;
use crate::integrations::http_client;
use crate::store::Store;
use crate::tidal::models::Track;
use api::{AuthError, Credentials, SessionKey};

/// Last.fm accepts at most 50 scrobbles per `track.scrobble` call.
const BATCH: usize = 50;

struct LastFmBackend;

impl Backend for LastFmBackend {
    const SERVICE: &'static str = "lastfm";
    const KEYRING_USER: &'static str = "lastfm";
    const NAME: &'static str = "Last.fm";
    const BATCH: usize = BATCH;
    type Secret = SessionKey;

    fn parse_secret(raw: &str) -> Option<Self::Secret> {
        SessionKey::parse(raw)
    }

    fn secret_str(secret: &Self::Secret) -> &str {
        secret.as_str()
    }

    fn serialize_listen(track: &Track, started_at: i64) -> Option<String> {
        let entry = payload::from_track(track, started_at)?;
        serde_json::to_string(&entry).ok()
    }

    fn is_expired(payload: &str, now_secs: i64) -> bool {
        payload::is_expired(payload, now_secs)
    }

    fn refused_toast() -> &'static str {
        tr(
            "Last.fm refuse la session : reconnectez-vous dans les réglages",
            "Last.fm refuses the session: reconnect in the settings",
        )
    }

    async fn send_now_playing(
        client: &reqwest::Client,
        sk: &Self::Secret,
        track: &Track,
    ) -> Result<(), SendError> {
        let Some(creds) = credentials() else {
            return Err(SendError::Stopped);
        };
        api::update_now_playing(client, &creds, sk, track).await
    }

    async fn send_batch(
        client: &reqwest::Client,
        sk: &Self::Secret,
        payloads: Vec<String>,
    ) -> Result<(), SendError> {
        let Some(creds) = credentials() else {
            return Err(SendError::Stopped);
        };
        let entries: Vec<payload::ScrobbleEntry> = payloads
            .iter()
            .filter_map(|s| serde_json::from_str(s).ok())
            .collect();
        if entries.is_empty() {
            return Ok(());
        }
        api::scrobble(client, &creds, sk, &entries).await
    }
}

static CHANNEL: LazyLock<Channel<LastFmBackend>> = LazyLock::new(Channel::new);

/// Pending browser authorization token between `auth_start` and `auth_finish`.
struct PendingAuth {
    token: String,
    auth_url: String,
}

static PENDING_AUTH: Mutex<Option<PendingAuth>> = Mutex::new(None);

/// State shown in Settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct LastFmStatus {
    /// Connected account, `None` if scrobbling is off.
    pub user: Option<String>,
    pub refused: bool,
    /// Build's API credentials refused by Last.fm: submission paused, queue kept.
    pub stopped: bool,
    /// Scrobbles not sent yet.
    pub pending: u32,
    /// Pending browser authorization URL while waiting for the user to finish.
    pub auth_url: Option<String>,
}

/// True when `LASTFM_API_KEY` and `LASTFM_API_SECRET` are both set (at launch or built in).
pub fn available() -> bool {
    credentials().is_some()
}

fn credentials() -> Option<Credentials> {
    if cfg!(feature = "e2e") {
        return None;
    }
    let read = |runtime: &str, embedded: Option<&'static str>| {
        std::env::var(runtime)
            .ok()
            .or_else(|| embedded.map(str::to_owned))
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_graphic()))
    };
    let api_key = read("LASTFM_API_KEY", option_env!("SEAGLASS_LASTFM_API_KEY"))?;
    let api_secret = read(
        "LASTFM_API_SECRET",
        option_env!("SEAGLASS_LASTFM_API_SECRET"),
    )?;
    Some(Credentials {
        api_key,
        api_secret,
    })
}

pub fn start(app: AppHandle, store: Option<Arc<Store>>, sign_ins: watch::Receiver<u64>) {
    if !available() {
        return;
    }
    CHANNEL.start(app, store, sign_ins);
}

pub fn now_playing(track: &Track) {
    if !available() {
        return;
    }
    CHANNEL.now_playing(track);
}

pub fn listened(store: &Store, track: &Track, started_at: i64) {
    if !available() {
        return;
    }
    CHANNEL.listened(store, track, started_at);
}

pub async fn status() -> LastFmStatus {
    let auth_url = PENDING_AUTH
        .lock()
        .ok()
        .and_then(|p| p.as_ref().map(|a| a.auth_url.clone()));
    let state = CHANNEL.account_state().await;
    LastFmStatus {
        user: state.user,
        refused: state.refused,
        stopped: state.stopped,
        pending: state.pending,
        auth_url,
    }
}

/// Step 1: obtains a request token, opens Last.fm's authorization page in the system browser,
/// and returns the status with `auth_url` as a copyable fallback.
pub async fn auth_start(app: &AppHandle) -> Result<LastFmStatus, String> {
    let creds = require_credentials()?;
    require_store()?;
    let client = http_client()?;
    let token = api::get_token(&client, &creds).await?;
    let auth_url = api::authorize_url(&creds, &token)?;
    if let Ok(mut pending) = PENDING_AUTH.lock() {
        *pending = Some(PendingAuth {
            token,
            auth_url: auth_url.clone(),
        });
    }
    if let Err(e) = app.opener().open_url(&auth_url, None::<&str>) {
        tracing::warn!("Last.fm: system browser not opened: {e}");
    }
    Ok(status().await)
}

/// Step 2: exchanges the authorized request token for a permanent session key.
pub async fn auth_finish() -> Result<LastFmStatus, String> {
    let creds = require_credentials()?;
    require_store()?;
    let token = PENDING_AUTH
        .lock()
        .ok()
        .and_then(|p| p.as_ref().map(|a| a.token.clone()))
        .ok_or_else(|| {
            tr(
                "Ouvrez d'abord la page d'autorisation Last.fm",
                "Open the Last.fm authorization page first",
            )
            .to_owned()
        })?;
    let client = http_client()?;
    match api::get_session(&client, &creds, &token).await {
        Ok((sk, user)) => {
            clear_pending();
            CHANNEL.save_account(sk, user).await?;
            Ok(status().await)
        }
        Err(AuthError::NotAuthorized) => Err(tr(
            "Autorisez d'abord Seaglass sur Last.fm dans votre navigateur, puis cliquez sur « Terminer »",
            "Approve Seaglass on Last.fm in your browser first, then click “Finish”",
        )
        .to_owned()),
        Err(AuthError::TokenExpired) => {
            clear_pending();
            Err(tr(
                "La demande d'autorisation a expiré : recommencez la connexion",
                "The authorization request expired: start connecting again",
            )
            .to_owned())
        }
        Err(AuthError::Other(msg)) => Err(msg),
    }
}

pub async fn auth_cancel() -> LastFmStatus {
    clear_pending();
    status().await
}

/// Forgets the session key and empties the Last.fm queue.
pub async fn disconnect() -> Result<LastFmStatus, String> {
    clear_pending();
    CHANNEL.disconnect().await?;
    Ok(status().await)
}

/// Another TIDAL account signed in (`Channel::leave`).
pub async fn leave(store: Arc<Store>) -> Result<(), String> {
    clear_pending();
    CHANNEL.leave(store).await
}

fn clear_pending() {
    if let Ok(mut pending) = PENDING_AUTH.lock() {
        *pending = None;
    }
}

fn require_credentials() -> Result<Credentials, String> {
    credentials().ok_or_else(|| {
        tr(
            "Last.fm n'est pas configuré dans cette version",
            "Last.fm is not configured in this build",
        )
        .to_owned()
    })
}

fn require_store() -> Result<(), String> {
    if !CHANNEL.has_store() {
        return Err(tr(
            "envoi impossible : la base de l'app est indisponible",
            "cannot send listens: the app database is unavailable",
        )
        .to_owned());
    }
    Ok(())
}
