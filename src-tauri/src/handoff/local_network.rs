//! The phone's permission to reach the local network (#385), where the linked computer is.
//!
//! Android 17 blocks it for an app that targets it until the user grants `ACCESS_LOCAL_NETWORK`:
//! a call to the PC then only ends in a timeout, like a PC that is off. Asked for when the user
//! links or uses the computer, never by the background history sync. A refusal stops nothing: an
//! address reached through a VPN needs no permission, and the relay does not either. It only
//! changes what a failed call says. Nothing to ask elsewhere.

#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;

#[cfg(target_os = "android")]
use super::transport::PREFER_RELAY;
use crate::i18n::tr;

/// The permission was missing at some point since launch: meanwhile, calls could only go through
/// the relay.
#[cfg(target_os = "android")]
static WAS_MISSING: AtomicBool = AtomicBool::new(false);

/// Asks for the permission if it is missing, and waits for the user's answer.
pub async fn ask(app: &AppHandle) {
    #[cfg(target_os = "android")]
    {
        let mut granted = !missing().await;
        if !granted {
            WAS_MISSING.store(true, Ordering::Relaxed);
            let asked = tauri_plugin_seaglass_mobile::native(app)
                .request_local_network()
                .await;
            granted = match asked {
                Ok(granted) => granted,
                Err(e) => {
                    tracing::warn!("Handoff: local network permission not requested: {e}");
                    false
                }
            };
            if !granted {
                tracing::info!("Handoff: no access to the local network");
            }
        }
        // Granted since, by the prompt or in Android's settings: the relay was only preferred
        // because the local network was blocked.
        if granted && WAS_MISSING.swap(false, Ordering::Relaxed) {
            PREFER_RELAY.store(false, Ordering::Relaxed);
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

/// The system keeps the app off the local network, for want of the permission.
pub(super) async fn missing() -> bool {
    #[cfg(target_os = "android")]
    {
        tauri_plugin_seaglass_mobile::local_network_granted()
            .await
            .is_ok_and(|granted| !granted)
    }
    #[cfg(not(target_os = "android"))]
    false
}

/// What a call that did not reach the PC says when [`missing`].
pub(super) fn refused() -> String {
    tr(
        "Android bloque l'accès de Seaglass au réseau local : autorisez « Appareils à proximité » dans Paramètres › Applications › Seaglass › Autorisations (cet accès ne sert qu'à joindre votre ordinateur)",
        "Android blocks Seaglass's access to the local network: allow “Nearby devices” in Settings › Apps › Seaglass › Permissions (only used to reach your computer)",
    )
    .to_owned()
}
