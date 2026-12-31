//! Discord accounts that show the presence (#498); the presence itself is `UiSettings::discord`.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use super::super::CmdResult;
use crate::integrations::discord::accounts::{Accounts, DiscordAccount};

/// Gives the accounts to the commands, and each change to the page: a client that starts adds its
/// account while the settings are open.
pub(crate) fn manage(app: &AppHandle, accounts: &Arc<Accounts>) {
    app.manage(Arc::clone(accounts));
    let (app, mut changes) = (app.clone(), accounts.subscribe());
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let list = changes.borrow_and_update().clone();
            if let Err(e) = app.emit("discord-accounts", list) {
                tracing::warn!("Discord accounts not sent to the page: {e}");
            }
        }
    });
}

/// The accounts seen on this computer, the first one seen first.
#[tauri::command]
pub async fn discord_accounts(
    accounts: State<'_, Arc<Accounts>>,
) -> CmdResult<Vec<DiscordAccount>> {
    Ok(accounts.list())
}

/// Shows the presence on an account, or stops. The page gets the list like any other change, by the
/// event: returned here too, it could arrive after a newer one.
#[tauri::command]
pub async fn set_discord_account(
    accounts: State<'_, Arc<Accounts>>,
    id: String,
    on: bool,
) -> CmdResult<()> {
    accounts.set(&id, on).await
}
