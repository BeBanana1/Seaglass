//! Listening history synced with the linked computer (gitea#430).
//!
//! Same link and same server as the handoff: the phone always acts. Each call (`POST
//! api/plays/sync`) sends a batch of listens from here (since the last send) and asks for the PC's
//! since the last cursor received; the PC merges and answers without keeping anything. The merge
//! rules and the cursors are in `store/sync.rs`.
//!
//! Two devices signed in to different TIDAL accounts exchange nothing (#456): what another account
//! listened to was cleared when it left (`commands/account.rs`), and would come back this way.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::Link;
use crate::commands::AppState;
use crate::commands::settings::pins::is_uuid;
use crate::i18n::tr;
use crate::store::{Outgoing, PlayBatch, SYNC_BATCH, Store, SyncState};

/// Event emitted when received listens were added (their number as the payload).
pub const EVENT: &str = "history-synced";
/// Calls at most per sync: 100,000 listens each way.
const MAX_ROUNDS: usize = 100;
/// Automatic syncs (launch, statistics, handoff) are at least this far apart.
const MIN_INTERVAL_MS: i64 = 30_000;
/// At launch, let the app start first.
const LAUNCH_DELAY: Duration = Duration::from_secs(5);

/// Call from the phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    /// Phone identifier: the PC does not send it back its own listens.
    pub device: String,
    /// Last PC id already received.
    pub since: i64,
    /// TIDAL user these listens belong to; absent from 0.7.0 and before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<u64>,
    pub plays: PlayBatch,
}

/// Answer from the PC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResponse {
    /// PC identifier: if it changes, the phone starts over from scratch.
    pub device: String,
    /// Next `since`.
    pub cursor: i64,
    /// The PC has more listens after this batch.
    pub more: bool,
    /// The PC is signed in to another account: it took nothing and gives nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_account: bool,
    pub plays: PlayBatch,
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl SyncRequest {
    /// Call received by the PC, checked: `None` if it is inconsistent.
    pub fn received(self) -> Option<Self> {
        if !is_uuid(&self.device) || self.since < 0 {
            return None;
        }
        Some(Self {
            plays: self.plays.received(now_ms(), is_uuid)?,
            ..self
        })
    }
}

/// PC side: merges the phone's batch and answers with the next listens. Also returns the number of
/// listens added here.
pub fn answer(store: &Store, request: &SyncRequest) -> crate::store::Result<(SyncResponse, usize)> {
    let own = store.device_id()?;
    let accounts = store.owner()?.zip(request.account);
    if accounts.is_some_and(|(own, theirs)| own != theirs) {
        let refused = SyncResponse {
            device: own,
            cursor: request.since,
            more: false,
            other_account: true,
            plays: PlayBatch::default(),
        };
        return Ok((refused, 0));
    }
    let added = store.merge_plays(&request.plays, &own)?;
    let outbox =
        store.outgoing_plays(request.since, Outgoing::Except(&request.device), SYNC_BATCH)?;
    Ok((
        SyncResponse {
            device: own,
            cursor: outbox.cursor,
            more: outbox.more,
            other_account: false,
            plays: outbox.batch,
        },
        added,
    ))
}

/// `Store` on a blocking thread.
async fn blocking<T: Send + 'static>(
    store: &Arc<Store>,
    f: impl FnOnce(&Store) -> crate::store::Result<T> + Send + 'static,
) -> Result<T, String> {
    let store = Arc::clone(store);
    tokio::task::spawn_blocking(move || f(&store))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Phone side: exchanges until both sides are up to date. Returns the number of listens received
/// and added here.
pub async fn sync(link: &Link, store: &Arc<Store>) -> Result<usize, String> {
    let (own, account) = blocking(store, |s| Ok((s.device_id()?, s.owner()?))).await?;
    let mut state = blocking(store, Store::sync_state).await?;
    let mut received = 0;
    for _ in 0..MAX_ROUNDS {
        let pushed = state.pushed;
        let (outbox, owner) = blocking(store, move |s| {
            let outbox = s.outgoing_plays(pushed, Outgoing::Own, SYNC_BATCH)?;
            Ok((outbox, s.owner()?))
        })
        .await?;
        if owner != account {
            return account_left(received);
        }
        let request = SyncRequest {
            device: own.clone(),
            since: state.pulled,
            account,
            plays: outbox.batch,
        };
        let response = link.sync_plays(&request).await?;
        let bad_answer = || {
            tr(
                "réponse de l'ordinateur illisible",
                "unreadable answer from the computer",
            )
            .to_owned()
        };
        if !is_uuid(&response.device) || response.cursor < 0 {
            return Err(bad_answer());
        }
        if response.other_account {
            return Err(tr(
                "l'ordinateur est connecté à un autre compte TIDAL : les historiques d'écoute ne sont pas échangés",
                "the computer is signed in to another TIDAL account: the listening histories are not exchanged",
            )
            .to_owned());
        }
        if state.peer.as_deref() != Some(response.device.as_str()) {
            // Reinstalled PC with prior cursors: discard stale cursor state and restart from 0.
            if state.peer.is_some() || state.pulled != 0 || state.pushed != 0 {
                tracing::info!("History: linked computer changed, sync restarted from scratch");
                state = SyncState {
                    peer: Some(response.device),
                    ..SyncState::default()
                };
                continue;
            }
            // First exchange (since = 0, pushed = 0): record peer and process this first batch.
            state.peer = Some(response.device.clone());
        } else if response.cursor < state.pulled {
            return Err(bad_answer());
        }
        let plays = response
            .plays
            .received(now_ms(), is_uuid)
            .ok_or_else(bad_answer)?;
        state.pushed = outbox.cursor;
        state.pulled = response.cursor;
        let done = !outbox.more && !response.more;
        if done {
            state.synced_at = Some(now_ms());
        }
        let (own_id, saved) = (own.clone(), state.clone());
        let added = blocking(store, move |s| {
            if s.owner()? != account {
                return Ok(None);
            }
            let added = s.merge_plays(&plays, &own_id)?;
            s.set_sync_state(&saved)?;
            Ok(Some(added))
        })
        .await?;
        let Some(added) = added else {
            return account_left(received);
        };
        received += added;
        if done {
            return Ok(received);
        }
    }
    tracing::warn!("History: sync stopped after {MAX_ROUNDS} exchanges");
    Ok(received)
}

/// Another account signed in during the sync: its data was cleared, and what was still to come
/// belongs to the former one.
fn account_left(received: usize) -> Result<usize, String> {
    tracing::info!("History: another account signed in, sync stopped");
    Ok(received)
}

/// One sync at a time.
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Syncs with the linked computer if there is one, and tells the UI if listens arrived. `force`:
/// even if the last sync is very recent (button in Settings). Returns the date of the last
/// successful sync, `None` without a linked computer.
pub async fn sync_now(app: &AppHandle, force: bool) -> Result<Option<i64>, String> {
    let Some(store) = app.state::<AppState>().store.clone() else {
        return Ok(None);
    };
    let Some(mut link) = super::load().await? else {
        return Ok(None);
    };
    if force {
        super::local_network::ask(app).await;
    }
    // Link from before gitea#430 or PC without a tunnel until now: ask for the relay route (local
    // network only; without an answer, the next sync will try again).
    if link.relay().is_none()
        && let Ok(Some(route)) = link.fetch_relay().await
    {
        super::save_relay(Some(route.clone())).await?;
        link = link.with_relay(Some(route));
    }
    let Ok(_guard) = RUNNING.try_lock() else {
        // A sync is already running: it is enough.
        return Ok(blocking(&store, Store::sync_state).await?.synced_at);
    };
    let last = blocking(&store, Store::sync_state).await?.synced_at;
    if !force && last.is_some_and(|at| now_ms() - at < MIN_INTERVAL_MS) {
        return Ok(last);
    }
    let received = sync(&link, &store).await?;
    if received > 0 {
        tracing::info!("History: {received} listens received from the computer");
        let _ = app.emit(EVENT, received);
    }
    Ok(blocking(&store, Store::sync_state).await?.synced_at)
}

/// Silent sync in the background (launch, after a handoff): a failure (PC off, elsewhere) is only
/// logged.
pub fn spawn(app: &AppHandle, delay: Option<Duration>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
        if let Err(e) = sync_now(&app, false).await {
            tracing::info!("History: sync failed ({e})");
        }
    });
}

/// At launch, if a computer is linked.
pub fn spawn_at_launch(app: &AppHandle) {
    spawn(app, Some(LAUNCH_DELAY));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_checked() {
        let request = SyncRequest {
            device: "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d".into(),
            since: 0,
            account: None,
            plays: PlayBatch::default(),
        };
        assert!(request.clone().received().is_some());
        assert!(
            SyncRequest {
                device: "x".into(),
                ..request.clone()
            }
            .received()
            .is_none()
        );
        assert!(
            SyncRequest {
                since: -1,
                ..request
            }
            .received()
            .is_none()
        );
    }
}
