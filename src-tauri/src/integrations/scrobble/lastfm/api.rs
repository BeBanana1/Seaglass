//! Last.fm API 2.0 requests: desktop auth (`auth.getToken`, `auth.getSession`),
//! `track.updateNowPlaying`, `track.scrobble`, and MD5 request signing (`api_sig`).
//!
//! Secrets (`Credentials`, `SessionKey`) deliberately omit `Debug` and are never logged.

use std::fmt::Write;

use md5::{Digest, Md5};
use reqwest::Url;
use serde::Deserialize;
use serde_json::Value;

use super::payload::{ScrobbleEntry, now_playing_params, scrobble_params};
use crate::i18n::{tr, trf};
use crate::integrations::scrobble::SendError;

const API: &str = "https://ws.audioscrobbler.com/2.0/";
const AUTH_URL: &str = "https://www.last.fm/api/auth/";

/// Application credentials (`LASTFM_API_KEY` / `LASTFM_API_SECRET`), without `Debug`.
#[derive(Clone)]
pub(crate) struct Credentials {
    pub api_key: String,
    pub api_secret: String,
}

/// User session key (`sk`), without `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SessionKey(String);

impl SessionKey {
    pub fn parse(raw: &str) -> Option<Self> {
        let sk = raw.trim();
        let valid = !sk.is_empty() && sk.len() <= 256 && sk.chars().all(|c| c.is_ascii_graphic());
        valid.then(|| Self(sk.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub(crate) enum AuthError {
    /// Error 14: the user has not approved the token on Last.fm yet.
    NotAuthorized,
    /// Error 4 or 15: the pending token is invalid or expired.
    TokenExpired,
    Other(String),
}

/// Computes `api_sig` according to Last.fm's specification: sort parameters (excluding `format`
/// and `callback`) by UTF-8 key order, concatenate `<key><value>`, append `secret`, and take the
/// lowercase MD5 hex digest.
pub(crate) fn sign(params: &[(&str, &str)], secret: &str) -> String {
    let mut sorted: Vec<(&str, &str)> = params
        .iter()
        .copied()
        .filter(|(k, _)| *k != "format" && *k != "callback")
        .collect();
    sorted.sort_unstable_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(b.1)));

    let mut hasher = Md5::new();
    for (k, v) in sorted {
        hasher.update(k.as_bytes());
        hasher.update(v.as_bytes());
    }
    hasher.update(secret.as_bytes());

    let mut hex = String::with_capacity(32);
    for byte in hasher.finalize() {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

pub(crate) fn authorize_url(creds: &Credentials, token: &str) -> Result<String, String> {
    Url::parse_with_params(
        AUTH_URL,
        &[("api_key", creds.api_key.as_str()), ("token", token)],
    )
    .map(String::from)
    .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct ApiErrorBody {
    error: Option<u32>,
}

#[derive(Deserialize)]
struct TokenResponse {
    token: Option<String>,
    error: Option<u32>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct SessionResponse {
    session: Option<SessionBody>,
    error: Option<u32>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct SessionBody {
    name: String,
    key: String,
}

pub(crate) async fn get_token(
    client: &reqwest::Client,
    creds: &Credentials,
) -> Result<String, String> {
    let sig = sign(
        &[("method", "auth.getToken"), ("api_key", &creds.api_key)],
        &creds.api_secret,
    );
    let response = client
        .get(API)
        .query(&[
            ("method", "auth.getToken"),
            ("api_key", &creds.api_key),
            ("api_sig", &sig),
            ("format", "json"),
        ])
        .send()
        .await
        .map_err(unreachable)?;
    let status = response.status();
    let text = response.text().await.map_err(unreachable)?;
    if let Ok(parsed) = serde_json::from_str::<TokenResponse>(&text) {
        if let Some(code) = parsed.error {
            return Err(format_api_error(code, parsed.message.as_deref()));
        }
        if let Some(token) = parsed.token.filter(|t| !t.trim().is_empty()) {
            return Ok(token);
        }
    }
    Err(trf!(
        "Last.fm ne répond pas ({})",
        "Last.fm is not responding ({})",
        status.as_u16()
    ))
}

pub(crate) async fn get_session(
    client: &reqwest::Client,
    creds: &Credentials,
    token: &str,
) -> Result<(SessionKey, String), AuthError> {
    let sig = sign(
        &[
            ("method", "auth.getSession"),
            ("api_key", &creds.api_key),
            ("token", token),
        ],
        &creds.api_secret,
    );
    let response = client
        .get(API)
        .query(&[
            ("method", "auth.getSession"),
            ("api_key", &creds.api_key),
            ("token", token),
            ("api_sig", &sig),
            ("format", "json"),
        ])
        .send()
        .await
        .map_err(|e| AuthError::Other(unreachable(e)))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| AuthError::Other(unreachable(e)))?;
    if let Ok(parsed) = serde_json::from_str::<SessionResponse>(&text) {
        if let Some(code) = parsed.error {
            return Err(match code {
                14 => AuthError::NotAuthorized,
                4 | 15 => AuthError::TokenExpired,
                _ => AuthError::Other(format_api_error(code, parsed.message.as_deref())),
            });
        }
        if let Some(session) = parsed.session
            && let Some(sk) = SessionKey::parse(&session.key)
            && !session.name.trim().is_empty()
        {
            return Ok((sk, session.name));
        }
    }
    Err(AuthError::Other(trf!(
        "Last.fm ne répond pas ({})",
        "Last.fm is not responding ({})",
        status.as_u16()
    )))
}

pub(crate) async fn update_now_playing(
    client: &reqwest::Client,
    creds: &Credentials,
    sk: &SessionKey,
    track: &crate::tidal::models::Track,
) -> Result<(), SendError> {
    let Some(mut params) = now_playing_params(track) else {
        return Ok(());
    };
    params.push(("method".to_owned(), "track.updateNowPlaying".to_owned()));
    post_signed(client, creds, sk, params, false).await
}

pub(crate) async fn scrobble(
    client: &reqwest::Client,
    creds: &Credentials,
    sk: &SessionKey,
    entries: &[ScrobbleEntry],
) -> Result<(), SendError> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut params = scrobble_params(entries);
    params.push(("method".to_owned(), "track.scrobble".to_owned()));
    post_signed(client, creds, sk, params, true).await
}

async fn post_signed(
    client: &reqwest::Client,
    creds: &Credentials,
    sk: &SessionKey,
    mut params: Vec<(String, String)>,
    check_ignored: bool,
) -> Result<(), SendError> {
    params.push(("api_key".to_owned(), creds.api_key.clone()));
    params.push(("sk".to_owned(), sk.as_str().to_owned()));

    let sig = {
        let pairs: Vec<(&str, &str)> = params
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        sign(&pairs, &creds.api_secret)
    };
    params.push(("api_sig".to_owned(), sig));
    params.push(("format".to_owned(), "json".to_owned()));

    let response = client.post(API).form(&params).send().await.map_err(|e| {
        tracing::info!("Last.fm unreachable: {}", e.without_url());
        SendError::Retry(None)
    })?;
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    let outcome = if check_ignored {
        parse_scrobble_response(status, &body)
    } else {
        parse_api_response(status, &body)
    };
    if let Err(ref e) = outcome {
        tracing::info!(
            "Last.fm: request failed ({status}, {e:?}): {}",
            body.chars().take(300).collect::<String>()
        );
    }
    outcome
}

fn parse_api_response(status: u16, body: &str) -> Result<(), SendError> {
    let parsed = serde_json::from_str::<ApiErrorBody>(body);
    if (200..=299).contains(&status) && parsed.is_err() {
        return Err(SendError::Retry(None));
    }
    let api_error = parsed.ok().and_then(|b| b.error);
    classify(status, api_error)
}

fn parse_scrobble_response(status: u16, body: &str) -> Result<(), SendError> {
    let Ok(val) = serde_json::from_str::<Value>(body) else {
        if (200..=299).contains(&status) {
            return Err(SendError::Retry(None));
        }
        return classify(status, None);
    };
    let api_error = val.get("error").and_then(json_u32);
    classify(status, api_error)?;

    if let Some(scrobbles) = val.get("scrobbles") {
        let ignored = scrobbles
            .pointer("/@attr/ignored")
            .and_then(json_u32)
            .unwrap_or(0);
        if ignored > 0 {
            let codes = collect_ignored_codes(scrobbles.get("scrobble"));
            tracing::warn!("Last.fm: {ignored} scrobble(s) ignored by Last.fm (codes: {codes:?})");
        }
    }
    Ok(())
}

fn collect_ignored_codes(scrobble: Option<&Value>) -> Vec<u32> {
    let items: Vec<&Value> = match scrobble {
        Some(Value::Array(arr)) => arr.iter().collect(),
        Some(obj @ Value::Object(_)) => vec![obj],
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|item| item.pointer("/ignoredMessage/code").and_then(json_u32))
        .filter(|code| *code != 0)
        .collect()
}

fn json_u32(v: &Value) -> Option<u32> {
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u32>().ok()))
}

/// Maps HTTP status and Last.fm JSON error code to what the runner should do.
fn classify(http_status: u16, api_error: Option<u32>) -> Result<(), SendError> {
    if let Some(code) = api_error {
        return match code {
            // Invalid authentication / invalid session key: user must reconnect.
            4 | 9 => Err(SendError::Unauthorized),
            // Invalid API key / invalid signature / suspended API key: build credentials broken.
            10 | 13 | 26 => Err(SendError::Stopped),
            // Invalid parameters: malformed entry.
            6 => Err(SendError::Rejected),
            // Operation failed, service offline, temporary error, rate limit exceeded.
            8 | 11 | 16 | 29 => Err(SendError::Retry(None)),
            _ => Err(SendError::Retry(None)),
        };
    }
    match http_status {
        200..=299 => Ok(()),
        401 | 403 => Err(SendError::Unauthorized),
        408 | 429 => Err(SendError::Retry(None)),
        400..=499 => Err(SendError::Rejected),
        _ => Err(SendError::Retry(None)),
    }
}

fn format_api_error(code: u32, message: Option<&str>) -> String {
    match code {
        10 | 13 | 26 => tr(
            "identifiants API Last.fm refusés par le service",
            "Last.fm API credentials refused by the service",
        )
        .to_owned(),
        11 | 16 | 29 => tr(
            "Last.fm est temporairement indisponible, réessayez",
            "Last.fm is temporarily unavailable, try again",
        )
        .to_owned(),
        _ => match message.map(str::trim).filter(|m| !m.is_empty()) {
            Some(msg) => trf!("Last.fm ({code}) : {msg}", "Last.fm ({code}): {msg}"),
            None => trf!(
                "Last.fm a refusé la requête ({code})",
                "Last.fm refused the request ({code})"
            ),
        },
    }
}

fn unreachable(e: reqwest::Error) -> String {
    trf!(
        "Last.fm injoignable ({})",
        "Last.fm unreachable ({})",
        e.without_url()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_signature_matches_rfc1321_and_lastfm_rules() {
        // RFC 1321 test vectors via `sign` with empty params + secret.
        assert_eq!(sign(&[], ""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(sign(&[], "abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            sign(&[], "message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );

        // Unsorted keys + ignored `format`/`callback` + UTF-8 value.
        let sig = sign(
            &[
                ("track", "Café"),
                ("format", "json"),
                ("callback", "http://example"),
                ("api_key", "key123"),
                ("method", "track.scrobble"),
                ("artist", "Björk"),
            ],
            "secret456",
        );
        // Expected string: "api_keykey123artistBjörkmethodtrack.scrobbletrackCafésecret456"
        let expected = sign(
            &[("", "api_keykey123artistBjörkmethodtrack.scrobbletrackCafé")],
            "secret456",
        );
        assert_eq!(sig, expected);
        assert_eq!(sig.len(), 32);
    }

    #[test]
    fn classifies_http_and_api_errors() {
        assert_eq!(classify(200, None), Ok(()));
        assert_eq!(classify(200, Some(9)), Err(SendError::Unauthorized));
        assert_eq!(classify(200, Some(4)), Err(SendError::Unauthorized));
        assert_eq!(classify(200, Some(10)), Err(SendError::Stopped));
        assert_eq!(classify(200, Some(13)), Err(SendError::Stopped));
        assert_eq!(classify(200, Some(26)), Err(SendError::Stopped));
        assert_eq!(classify(200, Some(6)), Err(SendError::Rejected));
        assert_eq!(classify(200, Some(8)), Err(SendError::Retry(None)));
        assert_eq!(classify(200, Some(11)), Err(SendError::Retry(None)));
        assert_eq!(classify(200, Some(16)), Err(SendError::Retry(None)));
        assert_eq!(classify(200, Some(29)), Err(SendError::Retry(None)));
        assert_eq!(classify(401, None), Err(SendError::Unauthorized));
        assert_eq!(classify(400, None), Err(SendError::Rejected));
        assert_eq!(classify(404, None), Err(SendError::Rejected));
        assert_eq!(classify(408, None), Err(SendError::Retry(None)));
        assert_eq!(classify(429, None), Err(SendError::Retry(None)));
        assert_eq!(classify(503, None), Err(SendError::Retry(None)));
        assert_eq!(
            parse_api_response(200, "<html>502 gateway</html>"),
            Err(SendError::Retry(None))
        );
        assert_eq!(
            parse_scrobble_response(200, "not json"),
            Err(SendError::Retry(None))
        );
    }

    #[test]
    fn parses_scrobble_responses_including_http_200_ignored_and_errors() {
        let ok = r#"{"scrobbles":{"@attr":{"accepted":2,"ignored":0},"scrobble":[{},{}]}}"#;
        assert_eq!(parse_scrobble_response(200, ok), Ok(()));

        // Single scrobble comes back as an object, with ignoredMessage code as string.
        let ignored_single = r##"{
            "scrobbles": {
                "@attr": {"accepted": 0, "ignored": "1"},
                "scrobble": {
                    "ignoredMessage": {"code": "3", "#text": "Timestamp too old"}
                }
            }
        }"##;
        assert_eq!(parse_scrobble_response(200, ignored_single), Ok(()));
        let val: Value = serde_json::from_str(ignored_single).unwrap();
        assert_eq!(
            collect_ignored_codes(val.pointer("/scrobbles/scrobble")),
            vec![3]
        );

        // Batch scrobble partially ignored with mixed numeric/string codes.
        let ignored_batch = r##"{
            "scrobbles": {
                "@attr": {"accepted": 1, "ignored": 2},
                "scrobble": [
                    {"ignoredMessage": {"code": "0", "#text": ""}},
                    {"ignoredMessage": {"code": 1, "#text": "Artist was ignored"}},
                    {"ignoredMessage": {"code": "2", "#text": "Track was ignored"}}
                ]
            }
        }"##;
        assert_eq!(parse_scrobble_response(200, ignored_batch), Ok(()));
        let val: Value = serde_json::from_str(ignored_batch).unwrap();
        assert_eq!(
            collect_ignored_codes(val.pointer("/scrobbles/scrobble")),
            vec![1, 2]
        );

        // Top-level Last.fm error inside HTTP 200.
        let err9 = r#"{"error":9,"message":"Invalid session key"}"#;
        assert_eq!(
            parse_scrobble_response(200, err9),
            Err(SendError::Unauthorized)
        );

        let err26 = r#"{"error":26,"message":"Suspended API key"}"#;
        assert_eq!(parse_scrobble_response(200, err26), Err(SendError::Stopped));
    }
}
