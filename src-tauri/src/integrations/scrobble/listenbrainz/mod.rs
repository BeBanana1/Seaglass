//! Listen submission to ListenBrainz (gitea#431), optional, desktop and Android.
//!
//! The user's token, checked by `validate-token`, is kept in the keyring with its account name: its
//! presence is the only switch. The player announces the start of a track (`now_playing`, not
//! queued: it only matters at the time) and every counted listen (`listened`, rule of
//! `player::listen`), queued in SQLite (`store::scrobbles`).

mod api;
mod payload;

use std::sync::{Arc, LazyLock};

use serde::Serialize;
use tauri::AppHandle;
use tokio::sync::watch;

use super::SendError;
use super::runner::{Backend, Channel};
use crate::i18n::tr;
use crate::integrations::http_client;
use crate::store::Store;
use crate::tidal::models::Track;
use api::Token;
use payload::ListenType;

/// Listens per `import` request (ListenBrainz accepts 1,000).
const BATCH: usize = 100;

struct ListenBrainzBackend;

impl Backend for ListenBrainzBackend {
    const SERVICE: &'static str = "listenbrainz";
    const KEYRING_USER: &'static str = "listenbrainz";
    const NAME: &'static str = "ListenBrainz";
    const BATCH: usize = BATCH;
    type Secret = Token;

    fn parse_secret(raw: &str) -> Option<Self::Secret> {
        Token::parse(raw)
    }

    fn secret_str(secret: &Self::Secret) -> &str {
        secret.as_str()
    }

    fn serialize_listen(track: &Track, started_at: i64) -> Option<String> {
        payload::listen(track, Some(started_at)).map(|v| v.to_string())
    }

    fn refused_toast() -> &'static str {
        tr(
            "ListenBrainz refuse le jeton : reconnectez-vous dans les réglages",
            "ListenBrainz refuses the token: reconnect in the settings",
        )
    }

    async fn send_now_playing(
        client: &reqwest::Client,
        token: &Self::Secret,
        track: &Track,
    ) -> Result<(), SendError> {
        let Some(listen) = payload::listen(track, None) else {
            return Ok(());
        };
        api::submit(client, token, ListenType::PlayingNow, vec![listen]).await
    }

    async fn send_batch(
        client: &reqwest::Client,
        token: &Self::Secret,
        payloads: Vec<String>,
    ) -> Result<(), SendError> {
        let listens: Vec<serde_json::Value> = payloads
            .iter()
            .filter_map(|s| serde_json::from_str(s).ok())
            .collect();
        if listens.is_empty() {
            return Ok(());
        }
        let kind = if listens.len() == 1 {
            ListenType::Single
        } else {
            ListenType::Import
        };
        api::submit(client, token, kind, listens).await
    }
}

static CHANNEL: LazyLock<Channel<ListenBrainzBackend>> = LazyLock::new(Channel::new);

/// State shown in Settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../src/lib/bindings/",
        rename = "ListenBrainzStatus"
    )
)]
pub struct Status {
    /// Connected account, `None` if submission is off.
    pub user: Option<String>,
    pub refused: bool,
    /// Listens not sent yet.
    pub pending: u32,
}

pub fn start(app: AppHandle, store: Option<Arc<Store>>, sign_ins: watch::Receiver<u64>) {
    CHANNEL.start(app, store, sign_ins);
}

pub fn now_playing(track: &Track) {
    CHANNEL.now_playing(track);
}

pub fn listened(store: &Store, track: &Track, started_at: i64) {
    CHANNEL.listened(store, track, started_at);
}

pub async fn status() -> Status {
    let state = CHANNEL.account_state().await;
    Status {
        user: state.user,
        refused: state.refused,
        pending: state.pending,
    }
}

/// Checks the pasted token, keeps it and (re)starts the submission.
pub async fn connect(raw: String) -> Result<Status, String> {
    let token = Token::parse(&raw).ok_or_else(|| {
        tr(
            "jeton ListenBrainz invalide : collez-le tel quel",
            "invalid ListenBrainz token: paste it as is",
        )
        .to_owned()
    })?;
    if !CHANNEL.has_store() {
        return Err(tr(
            "envoi impossible : la base de l'app est indisponible",
            "cannot send listens: the app database is unavailable",
        )
        .to_owned());
    }
    let user = api::validate(&http_client()?, &token).await?;
    CHANNEL.save_account(token, user).await?;
    Ok(status().await)
}

/// Forgets the token and empties the queue: pending listens will not go to another account
/// connected afterwards.
pub async fn disconnect() -> Result<Status, String> {
    CHANNEL.disconnect().await?;
    Ok(status().await)
}

/// Another TIDAL account signed in (`Channel::leave`).
pub async fn leave(store: Arc<Store>) -> Result<(), String> {
    CHANNEL.leave(store).await
}
