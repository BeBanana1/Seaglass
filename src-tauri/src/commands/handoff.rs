//! Linked computer and playback handoff (#414), phone side: link by pasting
//! the address of the PC's remote control, "Resume here", "Continue on the PC".

#[cfg(target_os = "android")]
use std::sync::{
    Arc,
    atomic::{AtomicI16, Ordering},
};

#[cfg(target_os = "android")]
use tauri::Emitter;
use tauri::{AppHandle, State};

use super::{AppState, CmdResult};
use crate::handoff::{self, Link, LinkInfo};
use crate::i18n::{tr, trf};

#[cfg(target_os = "android")]
const QR_SCANNER_DOWNLOAD_EVENT: &str = "qr-scanner-download";

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_UNAVAILABLE: &str = "scanner-unavailable";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_DOWNLOADING: &str = "scanner-downloading";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_DOWNLOAD_FAILED: &str = "scanner-download-failed";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_FAILED: &str = "scanner-failed";

/// Result of [`scan_computer_link`] (#178): links the computer, reports cancellation, or
/// returns a retryable module-download error without losing the action.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub enum ScanComputerResult {
    /// QR code read and computer linked.
    Linked { link: LinkInfo },
    /// User backed out of the scanner screen.
    Cancelled,
    /// Scanner module still downloading or download failed: UI shows `message` with Retry.
    Retryable { message: String },
}

async fn linked() -> CmdResult<Link> {
    handoff::load()
        .await?
        .ok_or_else(|| tr("aucun ordinateur lié", "no linked computer").to_owned())
}

/// Linked computer, or `null`.
#[tauri::command]
pub async fn linked_computer(state: State<'_, AppState>) -> CmdResult<Option<LinkInfo>> {
    let Some(link) = handoff::load().await? else {
        return Ok(None);
    };
    let synced_at = state
        .store
        .as_ref()
        .and_then(|s| s.sync_state().ok())
        .and_then(|s| s.synced_at);
    Ok(Some(LinkInfo {
        synced_at,
        ..link.info()
    }))
}

/// Links the computer whose remote control address is `link` (with its code after
/// `#`): verified with the PC before being kept.
#[tauri::command]
pub async fn link_computer(app: AppHandle, link: String) -> CmdResult<LinkInfo> {
    link_with(&app, &link).await
}

/// Scans the QR code of the PC's remote control (#115, #178), then links it like
/// [`link_computer`].
#[cfg(target_os = "android")]
#[tauri::command]
pub async fn scan_computer_link(app: AppHandle) -> CmdResult<ScanComputerResult> {
    let last_pct = Arc::new(AtomicI16::new(-2));
    let progress_app = app.clone();
    let scanned = tauri_plugin_seaglass_mobile::native(&app)
        .scan_qr(move |pct| {
            let encoded = pct.map(i16::from).unwrap_or(-1);
            if last_pct.swap(encoded, Ordering::Relaxed) != encoded
                && let Err(e) = progress_app.emit(QR_SCANNER_DOWNLOAD_EVENT, pct)
            {
                tracing::warn!("qr-scanner-download emit failed: {e}");
            }
        })
        .await;
    match scanned {
        Ok(Some(text)) => Ok(ScanComputerResult::Linked {
            link: link_with(&app, &text).await?,
        }),
        Ok(None) => Ok(ScanComputerResult::Cancelled),
        Err(raw) => classify_scan_error(&raw),
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn classify_scan_error(raw: &str) -> CmdResult<ScanComputerResult> {
    if raw.contains(SCANNER_UNAVAILABLE) {
        tracing::warn!("QR scanner unavailable: {raw}");
        return Err(tr(
            "scanner indisponible (services Google Play requis) : saisissez l'adresse à la main",
            "scanner unavailable (Google Play services required): type the address instead",
        )
        .to_owned());
    }
    if raw.contains(SCANNER_DOWNLOAD_FAILED) {
        tracing::warn!("QR scanner module download failed: {raw}");
        return Ok(ScanComputerResult::Retryable {
            message: tr(
                "impossible de télécharger le scanner : réessayez ou saisissez l'adresse à la main",
                "could not download the scanner: try again or type the address instead",
            )
            .to_owned(),
        });
    }
    if raw.contains(SCANNER_DOWNLOADING) {
        tracing::warn!("QR scanner module still downloading: {raw}");
        return Ok(ScanComputerResult::Retryable {
            message: tr(
                "le scanner est encore en cours de téléchargement : réessayez dans un instant",
                "the scanner is still downloading: try again in a moment",
            )
            .to_owned(),
        });
    }
    tracing::warn!("QR scan failed: {raw}");
    if let Some(code) = extract_error_code(raw, SCANNER_FAILED) {
        Err(trf!(
            "échec du scan (code {})",
            "scan failed (code {})",
            code
        ))
    } else {
        Err(tr("échec du scan", "scan failed").to_owned())
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn extract_error_code<'a>(raw: &'a str, prefix: &str) -> Option<&'a str> {
    let idx = raw.find(prefix)?;
    let rest = raw[idx + prefix.len()..].trim_start_matches([':', ' ']);
    let code = rest
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .next()
        .unwrap_or("");
    (!code.is_empty()).then_some(code)
}

/// Parses `link` (`url#code`, or address and code), checks it with the PC, then keeps it.
async fn link_with(app: &AppHandle, link: &str) -> CmdResult<LinkInfo> {
    let link = Link::parse(link).ok_or_else(|| {
        tr(
            "adresse non reconnue : copiez-la depuis Réglages › Application › Télécommande sur l'ordinateur",
            "address not recognized: copy it from Settings › App › Remote on the computer",
        )
        .to_owned()
    })?;
    link.check().await?;
    handoff::save(&link).await?;
    // Path through the relay (#430), learned here on the local network.
    let route = link.fetch_relay().await.unwrap_or_else(|e| {
        tracing::info!("Linked computer without a path through the relay ({e})");
        None
    });
    handoff::save_relay(route.clone()).await?;
    handoff::history::spawn(app, None);
    Ok(link.with_relay(route).info())
}

/// Forgets the linked computer.
#[tauri::command]
pub async fn unlink_computer() -> CmdResult<()> {
    handoff::clear().await
}

/// "Resume here": the linked computer's playback moves to this device.
#[tauri::command]
pub async fn handoff_pull(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    handoff::pull(&linked().await?, &state.player).await?;
    handoff::history::spawn(&app, None);
    Ok(())
}

/// "Continue on the computer": playback from here moves to the linked computer.
#[tauri::command]
pub async fn handoff_push(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    handoff::push(&linked().await?, &state.player).await?;
    handoff::history::spawn(&app, None);
    Ok(())
}

/// Syncs the listening history with the linked computer (#430): `force` for the
/// Settings button, otherwise nothing if the last sync is very recent (opening the
/// statistics). Date of the last successful sync, `null` without a linked computer.
#[tauri::command]
pub async fn sync_history(app: AppHandle, force: bool) -> CmdResult<Option<i64>> {
    handoff::history::sync_now(&app, force).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{self, Lang};

    #[test]
    fn classifies_scan_errors_in_both_languages() {
        let prev = i18n::current();
        for lang in [Lang::En, Lang::Fr] {
            i18n::set(lang);

            let unavail =
                classify_scan_error("Plugin invoke error: scanner-unavailable: gms=1").unwrap_err();
            assert!(
                unavail.contains("Google Play"),
                "expected Google Play message for {lang:?}, got {unavail}"
            );

            let downloading = classify_scan_error("scanner-downloading: code=200").unwrap();
            assert!(matches!(downloading, ScanComputerResult::Retryable { .. }));

            let dl_failed = classify_scan_error("scanner-download-failed: state=5 err=0").unwrap();
            assert!(matches!(dl_failed, ScanComputerResult::Retryable { .. }));
            assert_ne!(downloading, dl_failed);

            let with_code = classify_scan_error("scanner-failed: 205").unwrap_err();
            assert!(
                with_code.contains("205"),
                "expected code 205 in {with_code}"
            );

            let wrapped_code =
                classify_scan_error("Plugin invoke error: scanner-failed: 202 (camera)")
                    .unwrap_err();
            assert!(
                wrapped_code.contains("202"),
                "expected code 202 in {wrapped_code}"
            );

            let empty_code = classify_scan_error("scanner-failed:").unwrap_err();
            assert!(!empty_code.contains("code"));

            let unknown = classify_scan_error("unexpected internal failure").unwrap_err();
            assert!(!unknown.contains("unexpected internal failure"));
            assert!(!unknown.contains("code"));
        }
        i18n::set(prev);
    }
}
