//! PKCE sign-in (the only flow that gives FLAC, see the spike results) and storage of the
//! refresh token in the Windows Credential Manager.
//!
//! No token is ever logged, even truncated.

use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use reqwest::{StatusCode, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::models::SessionInfo;
use super::{Result, TidalError};

pub const REDIRECT_URI: &str = "https://tidal.com/android/login/auth";
const AUTHORIZE_URL: &str = "https://login.tidal.com/authorize";
const TOKEN_URL: &str = "https://auth.tidal.com/v1/oauth2/token";
const SCOPE: &str = "r_usr w_usr w_sub";

const KEYRING_SERVICE: &str = "seaglass";
const KEYRING_USER: &str = "tidal-refresh-token";

/// Client id: environment variable at launch, otherwise the `.env` value
/// injected at compile time by `build.rs`. Deliberately without `Debug`.
pub struct ClientCredentials {
    pub id: String,
    secret: Option<String>,
}

impl ClientCredentials {
    pub fn load() -> Result<Self> {
        // End-to-end tests (#111): the fake server needs no client, and the real one is never
        // sent to it (nor needed in CI, which has no `.env`).
        if cfg!(feature = "e2e") {
            return Ok(Self {
                id: "e2e-client".to_owned(),
                secret: None,
            });
        }
        let read = |runtime: &str, embedded: Option<&'static str>| {
            std::env::var(runtime)
                .ok()
                .or_else(|| embedded.map(str::to_owned))
                .filter(|v| !v.is_empty())
        };
        let id = read("TIDAL_CLIENT_ID", option_env!("SEAGLASS_TIDAL_CLIENT_ID"))
            .ok_or(TidalError::MissingClientId)?;
        let secret = read(
            "TIDAL_CLIENT_SECRET",
            option_env!("SEAGLASS_TIDAL_CLIENT_SECRET"),
        );
        Ok(Self { id, secret })
    }
}

#[cfg(test)]
impl ClientCredentials {
    /// For a client that sends nothing: CI has no `.env`.
    pub(super) fn none() -> Self {
        Self {
            id: String::new(),
            secret: None,
        }
    }
}

#[derive(Clone)]
pub struct PkceChallenge {
    verifier: String,
    challenge: String,
    unique_key: String,
}

impl PkceChallenge {
    pub fn new() -> Self {
        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let verifier = URL_SAFE_NO_PAD.encode(bytes);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let unique_key = format!("{:016x}", rand::rng().next_u64());
        Self {
            verifier,
            challenge,
            unique_key,
        }
    }

    pub fn authorize_url(&self, creds: &ClientCredentials) -> Result<Url> {
        Url::parse_with_params(
            AUTHORIZE_URL,
            [
                ("response_type", "code"),
                ("redirect_uri", REDIRECT_URI),
                ("client_id", creds.id.as_str()),
                ("lang", "EN"),
                ("appMode", "android"),
                ("client_unique_key", self.unique_key.as_str()),
                ("code_challenge", self.challenge.as_str()),
                ("code_challenge_method", "S256"),
                ("restrict_signup", "true"),
            ],
        )
        .map_err(|e| TidalError::Decode(format!("sign-in URL: {e}")))
    }
}

/// Extracts the authorization code if `url` is the redirect that ends the sign-in.
pub fn redirect_code(url: &Url) -> Option<String> {
    let Ok(expected) = Url::parse(REDIRECT_URI) else {
        return None;
    };
    if url.scheme() != expected.scheme()
        || url.host_str() != expected.host_str()
        || url.port() != expected.port()
        || url.path() != expected.path()
    {
        return None;
    }
    url.query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
}

pub struct Tokens {
    pub access: String,
    pub expires_at: Instant,
    /// Present after the code exchange. A refresh does not return one (checked on
    /// 2026-11-10, `live_refresh_rotation`); if it did, the app would keep it.
    pub refresh: Option<String>,
    /// User and country, given with the tokens (checked on 2026-12-23, same values as
    /// `sessions`): a restored session does not wait for that request (#310). `None` if TIDAL
    /// stops sending them.
    pub account: Option<SessionInfo>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    /// Read apart (`account`): an unexpected shape must not refuse the tokens. Also holds the
    /// account's email address: never logged.
    #[serde(default)]
    user: serde_json::Value,
}

impl From<TokenResponse> for Tokens {
    fn from(token: TokenResponse) -> Self {
        Self {
            access: token.access_token,
            expires_at: Instant::now() + Duration::from_secs(token.expires_in),
            refresh: token.refresh_token,
            account: RawAccount::deserialize(token.user)
                .ok()
                .filter(|a| !a.country_code.is_empty())
                .map(Into::into),
        }
    }
}

/// User and country, in the token answer (`user`) and in `sessions`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawAccount {
    user_id: u64,
    country_code: String,
}

impl From<RawAccount> for SessionInfo {
    fn from(raw: RawAccount) -> Self {
        Self {
            user_id: raw.user_id,
            country_code: raw.country_code,
        }
    }
}

#[derive(Deserialize, Default)]
struct TokenErrorBody {
    error: Option<String>,
    error_description: Option<String>,
}

pub async fn exchange_code(
    http: &reqwest::Client,
    creds: &ClientCredentials,
    challenge: &PkceChallenge,
    code: &str,
) -> Result<Tokens> {
    token_request(
        http,
        &[
            ("code", code),
            ("client_id", &creds.id),
            ("grant_type", "authorization_code"),
            ("redirect_uri", REDIRECT_URI),
            ("scope", SCOPE),
            ("code_verifier", &challenge.verifier),
            ("client_unique_key", &challenge.unique_key),
        ],
    )
    .await
}

pub async fn refresh(
    http: &reqwest::Client,
    creds: &ClientCredentials,
    refresh_token: &str,
) -> Result<Tokens> {
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", creds.id.as_str()),
    ];
    if let Some(secret) = &creds.secret {
        form.push(("client_secret", secret));
    }
    token_request(http, &form).await
}

async fn token_request(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<Tokens> {
    let resp = http
        .post(super::e2e::route(TOKEN_URL.to_owned()))
        .form(form)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        let body: TokenErrorBody = resp.json().await.unwrap_or_default();
        return Err(token_error(status, body));
    }
    let token: TokenResponse = resp
        .json()
        .await
        .map_err(|e| super::json_error("token response", e))?;
    Ok(token.into())
}

/// Only an explicit refusal invalidates the session: 400, 401 or 403 with an OAuth `error`
/// (TIDAL answers 400 `invalid_grant` to a dead refresh token). A server outage or a rate limit
/// (5xx, 429) is temporary, and so is a 403 without that code, from a proxy, a VPN exit or a
/// firewall: treated as refusals, they used to erase the refresh token and force a new sign-in
/// (gitea#252, #290).
fn token_error(status: StatusCode, body: TokenErrorBody) -> TidalError {
    let code = body.error.unwrap_or_default();
    let refused = !code.trim().is_empty() && matches!(status.as_u16(), 400 | 401 | 403);
    let message = format!("{code} {}", body.error_description.unwrap_or_default());
    let message = message.trim().to_owned();
    if refused {
        TidalError::Auth(format!("{status} {message}"))
    } else {
        TidalError::AuthUnavailable {
            status: status.as_u16(),
            message,
        }
    }
}

fn keyring_entry() -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?)
}

/// Runs a keyring call on a blocking thread (#276): on Android each one goes over JNI to the
/// Keystore, a Binder call, which must not hold an async worker.
pub(super) async fn blocking<T, F>(call: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(call)
        .await
        .map_err(|e| TidalError::Keyring(keyring::Error::PlatformFailure(Box::new(e))))?
}

pub fn store_refresh_token(token: &str) -> Result<()> {
    Ok(keyring_entry()?.set_password(token)?)
}

pub fn load_refresh_token() -> Result<Option<String>> {
    match keyring_entry()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Clears the token a restore was refused, unless a sign-in replaced it meanwhile (#310).
pub(super) fn clear_refused_token(refused: &str) -> Result<()> {
    match load_refresh_token()? {
        Some(stored) if stored == refused => clear_refresh_token(),
        _ => Ok(()),
    }
}

pub fn clear_refresh_token() -> Result<()> {
    match keyring_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The account comes with the tokens (#310); without it or with another shape, the tokens
    /// are still accepted and `sessions` is read instead.
    #[test]
    fn the_account_is_read_from_the_token_answer() {
        let account = |user: &str| {
            let json = format!(r#"{{"access_token":"a","expires_in":14400{user}}}"#);
            let tokens = Tokens::from(serde_json::from_str::<TokenResponse>(&json).unwrap());
            assert_eq!(tokens.access, "a");
            tokens.account.map(|a| (a.user_id, a.country_code))
        };
        assert_eq!(
            account(r#","user":{"userId":7,"countryCode":"CH","email":"x"},"user_id":7"#),
            Some((7, "CH".to_owned()))
        );
        assert_eq!(account(""), None);
        assert_eq!(account(r#","user":null"#), None);
        assert_eq!(
            account(r#","user":{"userId":"7","countryCode":"CH"}"#),
            None
        );
        assert_eq!(account(r#","user":{"userId":7,"countryCode":""}"#), None);
    }

    #[test]
    fn pkce_challenge_is_sha256_of_verifier() {
        let c = PkceChallenge::new();
        assert_eq!(c.verifier.len(), 43);
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(c.verifier.as_bytes()));
        assert_eq!(c.challenge, expected);
        assert_eq!(c.unique_key.len(), 16);
    }

    #[test]
    fn only_explicit_refusals_end_the_session() {
        // Answer to a dead refresh token, read on 2026-12-22.
        let refusal = || -> TokenErrorBody {
            serde_json::from_str(
                r#"{"error":"invalid_grant","error_description":"Token has invalid payload","status":400,"sub_status":1005}"#,
            )
            .unwrap()
        };
        let error = |code, body| token_error(StatusCode::from_u16(code).unwrap(), body);
        for code in [400, 401, 403] {
            assert!(
                matches!(error(code, refusal()), TidalError::Auth(m) if m.contains("invalid_grant"))
            );
            // A page of a proxy or of a firewall: no OAuth code (#290).
            for body in [
                TokenErrorBody::default(),
                serde_json::from_str(r#"{"error":""}"#).unwrap(),
            ] {
                assert!(matches!(
                    error(code, body),
                    TidalError::AuthUnavailable { status, .. } if status == code
                ));
            }
        }
        for code in [429, 500, 502, 503] {
            assert!(matches!(
                error(code, refusal()),
                TidalError::AuthUnavailable { status, .. } if status == code
            ));
        }
    }

    #[test]
    fn redirect_code_only_on_redirect_uri() {
        let ok = Url::parse("https://tidal.com/android/login/auth?code=abc123&state=x").unwrap();
        assert_eq!(redirect_code(&ok).as_deref(), Some("abc123"));
        for bad in [
            "https://login.tidal.com/authorize?code=abc123",
            "https://tidal.com/android/login/auth-other?code=abc123",
            "http://tidal.com/android/login/auth?code=abc123",
            "https://tidal.com:8443/android/login/auth?code=abc123",
        ] {
            let other = Url::parse(bad).unwrap();
            assert_eq!(redirect_code(&other), None, "{bad}");
        }
    }
}
