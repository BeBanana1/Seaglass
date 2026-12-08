//! Linked computer and playback handoff (#414), phone side: link by pasting
//! the address of the PC's remote control, "Resume here", "Continue on the PC".

use std::sync::Mutex;
#[cfg(target_os = "android")]
use std::sync::{
    Arc,
    atomic::{AtomicI16, Ordering},
};

use tauri::{AppHandle, Emitter, Manager, State};

use super::{AppState, CmdResult};
use crate::handoff::remote::{
    PlaybackTarget, RemoteAction, RemoteControlSnapshot, RemoteControlState,
};
use crate::handoff::{self, Link, LinkInfo};
use crate::i18n::{self, Lang, tr};

#[cfg(target_os = "android")]
const QR_SCANNER_DOWNLOAD_EVENT: &str = "qr-scanner-download";
const LINK_PREFILL_EVENT: &str = "open-link-computer";
const KEY_LAST_HOST: &str = "handoff.lastHost";
const MAX_PREFILL_HOST_LEN: usize = 256;
const MAX_PREFILL_CODE_LEN: usize = 64;

/// Pending `seaglass://link?host=…&code=…` pre-fill (#202), kept until the UI takes it.
static LINK_PREFILL: Mutex<Option<LinkPrefill>> = Mutex::new(None);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_UNAVAILABLE: &str = "scanner-unavailable";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_DOWNLOADING: &str = "scanner-downloading";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_DOWNLOAD_FAILED: &str = "scanner-download-failed";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const SCANNER_FAILED: &str = "scanner-failed";

#[cfg(target_os = "android")]
const _: () = {
    assert!(
        SCANNER_UNAVAILABLE.len() == tauri_plugin_seaglass_mobile::SCANNER_UNAVAILABLE.len()
            && const_eq(
                SCANNER_UNAVAILABLE,
                tauri_plugin_seaglass_mobile::SCANNER_UNAVAILABLE,
            )
    );
    assert!(
        SCANNER_DOWNLOADING.len() == tauri_plugin_seaglass_mobile::SCANNER_DOWNLOADING.len()
            && const_eq(
                SCANNER_DOWNLOADING,
                tauri_plugin_seaglass_mobile::SCANNER_DOWNLOADING,
            )
    );
    assert!(
        SCANNER_DOWNLOAD_FAILED.len()
            == tauri_plugin_seaglass_mobile::SCANNER_DOWNLOAD_FAILED.len()
            && const_eq(
                SCANNER_DOWNLOAD_FAILED,
                tauri_plugin_seaglass_mobile::SCANNER_DOWNLOAD_FAILED,
            )
    );
    assert!(
        SCANNER_FAILED.len() == tauri_plugin_seaglass_mobile::SCANNER_FAILED.len()
            && const_eq(SCANNER_FAILED, tauri_plugin_seaglass_mobile::SCANNER_FAILED)
    );
};

#[cfg(target_os = "android")]
const fn const_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Progress update emitted on `qr-scanner-download` while Play services installs the module (#178).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub struct QrScannerDownload {
    pub downloading: bool,
    pub percent: Option<u8>,
}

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

/// Address and code received via `seaglass://link?host=…&code=…` (#202) to pre-fill
/// the manual linking form without auto-linking.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct LinkPrefill {
    pub host: String,
    pub code: String,
}

fn parse_link_prefill(host: &str, code: &str) -> Option<LinkPrefill> {
    let host = host.trim();
    let code = code.trim();
    if host.is_empty()
        || code.is_empty()
        || host.len() > MAX_PREFILL_HOST_LEN
        || code.len() > MAX_PREFILL_CODE_LEN
    {
        return None;
    }
    let parsed = Link::parse(&format!("{host}#{code}"))?;
    let host = parsed.info().host;
    if !is_local_address(&host) {
        return None;
    }
    Some(LinkPrefill {
        host,
        code: parsed.code().to_owned(),
    })
}

/// The web remote is only served on the local network, so a pre-fill (which any web page
/// can trigger) only accepts a local address: private, CGNAT (Tailscale), link-local or
/// loopback IPs, `.local` names and single-label names. A public host would receive the
/// handoffs and the listening history after a single tap on "Link".
fn is_local_address(host_port: &str) -> bool {
    use std::net::IpAddr;
    let Ok(url) = reqwest::Url::parse(&format!("http://{host_port}/")) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    match host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        Ok(IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            ip.is_private()
                || ip.is_link_local()
                || ip.is_loopback()
                || (a == 100 && (b & 0xc0) == 64)
        }
        Ok(IpAddr::V6(ip)) => {
            let first = ip.segments()[0];
            ip.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
        Err(_) => host.ends_with(".local") || !host.contains('.'),
    }
}

/// Validates and stores a `seaglass://link?host=…&code=…` pre-fill (#202), then notifies
/// the UI to open Settings › Application › Linked computer.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn request_link_prefill(app: &AppHandle, host: String, code: String) {
    let Some(prefill) = parse_link_prefill(&host, &code) else {
        tracing::warn!("ignored invalid computer link prefill");
        return;
    };
    if let Ok(mut slot) = LINK_PREFILL.lock() {
        *slot = Some(prefill);
    }
    if let Err(e) = app.emit(LINK_PREFILL_EVENT, ()) {
        tracing::warn!("computer link prefill not announced to the UI: {e}");
    }
}

/// Pending `seaglass://link` pre-fill (#202), taken once by the UI.
#[tauri::command]
pub async fn take_computer_link_prefill() -> CmdResult<Option<LinkPrefill>> {
    Ok(LINK_PREFILL.lock().ok().and_then(|mut slot| slot.take()))
}

/// Last computer address linked on this phone (#202), used to pre-fill the Address field.
#[tauri::command]
pub async fn last_computer_host(state: State<'_, AppState>) -> CmdResult<Option<String>> {
    let Some(store) = state.store.as_ref() else {
        return Ok(None);
    };
    Ok(store.get_setting::<String>(KEY_LAST_HOST).ok().flatten())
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
    link_with(&app, parse_link(&link)?).await
}

/// Scans the QR code of the PC's remote control (#115, #178), then links it like
/// [`link_computer`].
#[cfg(target_os = "android")]
#[tauri::command]
pub async fn scan_computer_link(app: AppHandle) -> CmdResult<ScanComputerResult> {
    let last_state = Arc::new(AtomicI16::new(-3));
    let progress_app = app.clone();
    let scanned = tauri_plugin_seaglass_mobile::native(&app)
        .scan_qr(move |downloading, pct| {
            let encoded = if !downloading {
                -2
            } else {
                pct.map(i16::from).unwrap_or(-1)
            };
            if last_state.swap(encoded, Ordering::Relaxed) != encoded
                && let Err(e) = progress_app.emit(
                    QR_SCANNER_DOWNLOAD_EVENT,
                    QrScannerDownload {
                        downloading,
                        percent: pct,
                    },
                )
            {
                tracing::warn!("qr-scanner-download emit failed: {e}");
            }
        })
        .await;
    match scanned {
        Ok(Some(text)) => Ok(ScanComputerResult::Linked {
            link: link_with(&app, scanned_link(&text)?).await?,
        }),
        Ok(None) => Ok(ScanComputerResult::Cancelled),
        Err(raw) => classify_scan_error(&raw),
    }
}

/// Cancels an in-flight QR scanner module download before the camera opens (#178).
#[tauri::command]
pub async fn cancel_qr_scan(app: AppHandle) -> CmdResult<()> {
    #[cfg(target_os = "android")]
    {
        let _ = tauri_plugin_seaglass_mobile::native(&app)
            .cancel_qr_scan()
            .await;
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn classify_scan_error(raw: &str) -> CmdResult<ScanComputerResult> {
    classify_scan_error_in(raw, i18n::current())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn classify_scan_error_in(raw: &str, lang: Lang) -> CmdResult<ScanComputerResult> {
    let pick = |fr: &'static str, en: &'static str| match lang {
        Lang::Fr => fr,
        Lang::En => en,
    };
    if raw.contains(SCANNER_UNAVAILABLE) {
        tracing::warn!("QR scanner unavailable: {raw}");
        return Err(pick(
            "scanner indisponible (services Google Play requis) : scannez le QR code avec l'appareil photo ou saisissez l'adresse ci-dessous",
            "scanner unavailable (Google Play services required): scan the QR code with your camera app or type the address below",
        )
        .to_owned());
    }
    if raw.contains(SCANNER_DOWNLOAD_FAILED) {
        tracing::warn!("QR scanner module download failed: {raw}");
        return Ok(ScanComputerResult::Retryable {
            message: pick(
                "impossible de télécharger le scanner : réessayez ou saisissez l'adresse à la main",
                "could not download the scanner: try again or type the address instead",
            )
            .to_owned(),
        });
    }
    if raw.contains(SCANNER_DOWNLOADING) {
        tracing::warn!("QR scanner module still downloading: {raw}");
        return Ok(ScanComputerResult::Retryable {
            message: pick(
                "le scanner est encore en cours de téléchargement : réessayez dans un instant",
                "the scanner is still downloading: try again in a moment",
            )
            .to_owned(),
        });
    }
    tracing::warn!("QR scan failed: {raw}");
    if let Some(code) = extract_error_code(raw, SCANNER_FAILED) {
        Err(match lang {
            Lang::Fr => format!("échec du scan (code {code})"),
            Lang::En => format!("scan failed (code {code})"),
        })
    } else {
        Err(pick("échec du scan", "scan failed").to_owned())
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

/// Parses `link` (`url#code`, or address and code).
fn parse_link(link: &str) -> CmdResult<Link> {
    Link::parse(link).ok_or_else(|| {
        tr(
            "adresse non reconnue : copiez-la depuis Réglages › Application › Télécommande sur l'ordinateur",
            "address not recognized: copy it from Settings › App › Remote on the computer",
        )
        .to_owned()
    })
}

/// A scanned QR code links at once, without a tap: like the `seaglass://link` pre-fill, it
/// only accepts a local address (#215). The PC's QR code only ever holds its LAN address,
/// while a crafted one pointing at a public host would receive the listening history and
/// the handoffs. An address typed by hand stays unrestricted: the user chose it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn scanned_link(text: &str) -> CmdResult<Link> {
    let link = parse_link(text)?;
    if !is_local_address(&link.info().host) {
        tracing::warn!("QR code refused: not a local network address");
        return Err(tr(
            "ce QR code ne mène pas à un ordinateur du réseau local : scannez celui de Réglages › Application › Télécommande sur l'ordinateur",
            "this QR code does not lead to a computer on the local network: scan the one in Settings › App › Remote on the computer",
        )
        .to_owned());
    }
    Ok(link)
}

/// Checks `link` with the PC, then keeps it.
async fn link_with(app: &AppHandle, link: Link) -> CmdResult<LinkInfo> {
    link.check().await?;
    handoff::save(&link).await?;
    // Path through the relay (#430), learned here on the local network.
    let route = link.fetch_relay().await.unwrap_or_else(|e| {
        tracing::info!("Linked computer without a path through the relay ({e})");
        None
    });
    handoff::save_relay(route.clone()).await?;
    let info = link.with_relay(route).info();
    if let Some(store) = app.state::<AppState>().store.as_ref()
        && let Err(e) = store.set_setting(KEY_LAST_HOST, &info.host)
    {
        tracing::warn!("could not save last linked computer host: {e}");
    }
    handoff::history::spawn(app, None);
    Ok(info)
}

/// Forgets the linked computer.
#[tauri::command]
pub async fn unlink_computer(
    app: AppHandle,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    handoff::clear().await?;
    remote.select_phone(&app);
    Ok(())
}

/// "Resume here": the linked computer's playback moves to this device.
#[tauri::command]
pub async fn handoff_pull(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    handoff::pull(&linked().await?, &state.player).await?;
    remote.select_phone(&app);
    handoff::history::spawn(&app, None);
    Ok(())
}

/// "Continue on the computer": playback from here moves to the linked computer.
#[tauri::command]
pub async fn handoff_push(
    app: AppHandle,
    state: State<'_, AppState>,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    let link = linked().await?;
    let via_lan = handoff::push(&link, &state.player).await?;
    if via_lan && let Ok(view) = link.fetch_remote_view_lan().await {
        remote.select_computer(&app, link, Some(view));
    }
    handoff::history::spawn(&app, None);
    Ok(())
}

/// Active playback target and mirrored PC state (#176).
#[tauri::command]
pub async fn remote_control_state(
    remote: State<'_, RemoteControlState>,
) -> CmdResult<RemoteControlSnapshot> {
    Ok(remote.snapshot())
}

/// Switches the active playback target between this phone and the linked computer (#176).
#[tauri::command]
pub async fn set_playback_target(
    app: AppHandle,
    target: PlaybackTarget,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<RemoteControlSnapshot> {
    match target {
        PlaybackTarget::Phone => Ok(remote.select_phone(&app)),
        PlaybackTarget::Computer => {
            let link = linked().await?;
            Ok(remote.select_computer(&app, link, None))
        }
    }
}

/// Suspends or resumes the background SSE connection to the PC when the app goes hidden (#176).
#[tauri::command]
pub async fn set_remote_visible(
    app: AppHandle,
    visible: bool,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    remote.set_visible(&app, visible);
    Ok(())
}

/// Sends a playback or queue control command to the linked computer over the local network (#176).
#[tauri::command]
pub async fn remote_control_action(
    app: AppHandle,
    action: RemoteAction,
    remote: State<'_, RemoteControlState>,
) -> CmdResult<()> {
    remote.send_action(&app, action).await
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
    use crate::i18n::Lang;

    #[test]
    fn classifies_scan_errors_in_both_languages() {
        for lang in [Lang::En, Lang::Fr] {
            let unavail =
                classify_scan_error_in("Plugin invoke error: scanner-unavailable: gms=1", lang)
                    .unwrap_err();
            assert!(
                unavail.contains("Google Play"),
                "expected Google Play message for {lang:?}, got {unavail}"
            );

            let downloading =
                classify_scan_error_in("scanner-downloading: code=200", lang).unwrap();
            assert!(matches!(downloading, ScanComputerResult::Retryable { .. }));

            let dl_failed =
                classify_scan_error_in("scanner-download-failed: state=5 err=0", lang).unwrap();
            assert!(matches!(dl_failed, ScanComputerResult::Retryable { .. }));
            assert_ne!(downloading, dl_failed);

            let with_code = classify_scan_error_in("scanner-failed: 205", lang).unwrap_err();
            assert!(
                with_code.contains("205"),
                "expected code 205 in {with_code}"
            );

            let wrapped_code =
                classify_scan_error_in("Plugin invoke error: scanner-failed: 202 (camera)", lang)
                    .unwrap_err();
            assert!(
                wrapped_code.contains("202"),
                "expected code 202 in {wrapped_code}"
            );

            let empty_code = classify_scan_error_in("scanner-failed:", lang).unwrap_err();
            assert!(!empty_code.contains("code"));

            let unknown = classify_scan_error_in("unexpected internal failure", lang).unwrap_err();
            assert!(!unknown.contains("unexpected internal failure"));
            assert!(!unknown.contains("code"));
        }
    }

    #[test]
    fn a_scanned_link_must_be_local() {
        let code = "H4KX9QMT2WZP";
        assert!(scanned_link(&format!("http://203.0.113.5:47801/#{code}")).is_err());
        assert!(scanned_link(&format!("http://example.com:47801/#{code}")).is_err());
        for host in ["192.168.1.20:47801", "100.64.1.2:47801"] {
            let link = scanned_link(&format!("http://{host}/#{code}")).unwrap();
            assert_eq!(link.info().host, host);
        }
        assert!(scanned_link("not a link").is_err());
        // Typed by hand: no restriction.
        assert!(parse_link(&format!("http://203.0.113.5:47801/#{code}")).is_ok());
    }

    #[test]
    fn parses_link_prefill_safely() {
        assert_eq!(
            parse_link_prefill(" 192.168.1.20:47801 ", " h4kx-9qmt-2wzp "),
            Some(LinkPrefill {
                host: "192.168.1.20:47801".into(),
                code: "H4KX9QMT2WZP".into(),
            })
        );
        assert_eq!(
            parse_link_prefill("http://pc.local:47801/", "H4KX9QMT2WZP"),
            Some(LinkPrefill {
                host: "pc.local:47801".into(),
                code: "H4KX9QMT2WZP".into(),
            })
        );
        for (host, code) in [
            ("", "H4KX9QMT2WZP"),
            ("192.168.1.20:47801", ""),
            ("https://192.168.1.20:47801", "H4KX9QMT2WZP"),
            ("http://user:pass@192.168.1.20:47801", "H4KX9QMT2WZP"),
            ("192.168.1.20:47801", "SHORT"),
            ("192.168.1.20:47801", "H4KX9QMT2WZ0"),
            // Public hosts: any web page can open `seaglass://link`.
            ("8.8.8.8:47801", "H4KX9QMT2WZP"),
            ("100.128.0.1:47801", "H4KX9QMT2WZP"),
            ("example.com:47801", "H4KX9QMT2WZP"),
            ("evil.local.example.com", "H4KX9QMT2WZP"),
            ("[2001:db8::1]:47801", "H4KX9QMT2WZP"),
        ] {
            assert_eq!(parse_link_prefill(host, code), None, "{host}");
        }
        for host in [
            "10.0.0.5:47801",
            "172.16.4.2:47801",
            "100.101.102.103:47801",
            "169.254.1.1:47801",
            "[fd12::1]:47801",
            "[fe80::1]:47801",
            "desktop-pc:47801",
        ] {
            assert!(parse_link_prefill(host, "H4KX9QMT2WZP").is_some(), "{host}");
        }
        assert_eq!(parse_link_prefill(&"a".repeat(257), "H4KX9QMT2WZP"), None);
        assert_eq!(
            parse_link_prefill("192.168.1.20:47801", &"A".repeat(65)),
            None
        );
    }
}
