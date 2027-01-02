//! Everything about TIDAL's private API. The rest of the app only depends on `models`.

mod album_related;
pub mod api;
mod artist_extra;
pub mod auth;
pub mod availability;
mod backoff;
mod blocks;
pub mod cache;
mod catalog;
mod cleanup;
mod collection;
mod contributor;
mod credits;
mod date;
/// Fake TIDAL server of the end-to-end tests (#111), only with the `e2e` feature.
mod e2e;
mod feed;
mod folders;
mod hires;
pub mod home;
mod info;
mod later;
mod likes;
#[cfg(test)]
mod live_auth;
#[cfg(test)]
mod live_blocks;
#[cfg(test)]
mod live_cleanup;
#[cfg(test)]
mod live_collection;
#[cfg(test)]
mod live_feed;
#[cfg(test)]
mod live_folders;
#[cfg(test)]
mod live_later;
#[cfg(test)]
mod live_playlist_cache;
#[cfg(test)]
mod live_tests;
mod lookup;
mod lyrics;
mod manifest;
mod mix;
pub mod models;
mod paging;
mod playlist;
pub mod playlog;
pub mod pushkin;
mod rank;
mod raw;
mod releases;
mod request;
mod restoring;
mod revision;
pub mod rewind;
mod session;
pub mod soundtracks;
mod twin;
mod versions;

pub use api::TidalClient;
pub use catalog::LIBRARY_MAX;
pub use later::ArtistsRead;
/// Generic helper (no TIDAL format): reused by the playlist import (gitea#328).
pub(crate) use paging::try_join_bounded;
pub use raw::cover_sizes;

/// Upgrades a 160×160 TIDAL cover URL (from an older remote-control server) to 640×640.
pub(crate) fn large_cover_url(url: &str) -> Option<String> {
    raw::resized_from(url, 160, 640)
}

use crate::i18n::{tr, trf};

#[derive(Debug, thiserror::Error)]
pub enum TidalError {
    #[error(
        "{}",
        tr(
            "pas de session TIDAL, connexion requise",
            "no TIDAL session, please sign in"
        )
    )]
    NotLoggedIn,
    #[error(
        "{}",
        tr(
            "identifiant client absent : définir TIDAL_CLIENT_ID dans .env",
            "missing client ID: set TIDAL_CLIENT_ID in .env"
        )
    )]
    MissingClientId,
    #[error("{}", tr("connexion annulée", "sign-in cancelled"))]
    LoginCancelled,
    #[error("{}", trf!("authentification refusée : {}", "authentication refused: {}", .0))]
    Auth(String),
    /// The sign-in service answered, but not with a refusal: outage, rate limit, page of a
    /// proxy or of a firewall. The session is kept and the request can be tried again later;
    /// never an `Api` error, whose 4xx some callers read as "refused" or "not found" (#290).
    #[error("{}", trf!(
        "service de connexion TIDAL indisponible ({}){}",
        "TIDAL's sign-in service is unavailable ({}){}",
        .status,
        detail(.message)
    ))]
    AuthUnavailable { status: u16, message: String },
    #[error("{}", trf!("erreur API TIDAL {} : {}", "TIDAL API error {}: {}", .status, .message))]
    Api { status: u16, message: String },
    /// Always without a URL (see `From<reqwest::Error>`).
    #[error("{}", trf!("réseau : {}", "network: {}", .0))]
    Http(reqwest::Error),
    #[error("{}", trf!("réponse inattendue : {}", "unexpected response: {}", .0))]
    Decode(String),
    /// The resource changed since it was read (stale ETag, moved track). Message already in
    /// the current language.
    #[error("{0}")]
    Conflict(String),
    /// Tracks are added to a playlist in several requests: one failed after `added` new tracks
    /// went in (#294). Those the playlist already had are not counted.
    #[error("{}", trf!(
        "nouveaux titres ajoutés : {} sur {}, puis : {}",
        "new tracks added: {} of {}, then: {}",
        .added,
        .total,
        .cause
    ))]
    PartlyAdded {
        added: usize,
        total: usize,
        cause: Box<TidalError>,
    },
    /// A folder is created with its first playlists, the others are moved there: that failed, and
    /// the folder exists (#456).
    #[error("{}", trf!(
        "dossier « {} » créé, mais toutes les playlists n'y sont pas : {}",
        "folder “{}” created, but not all the playlists are in it: {}",
        .name,
        .cause
    ))]
    PartlyFiled {
        name: String,
        cause: Box<TidalError>,
    },
    #[error("{}", trf!(
        "flux protégé par DRM ({}), lecture impossible",
        "DRM-protected stream ({}), cannot play",
        .0
    ))]
    Drm(String),
    #[error("{}", trf!("format de flux non pris en charge : {}", "unsupported stream format: {}", .0))]
    UnsupportedStream(String),
    #[cfg_attr(
        not(any(target_os = "linux", target_os = "macos")),
        error("{}", trf!("Gestionnaire d'identifiants : {}", "Credential Manager: {}", .0))
    )]
    #[cfg_attr(
        target_os = "linux",
        error("{}", trf!("Trousseau du système (GNOME Keyring, KWallet) : {}", "System keyring (GNOME Keyring, KWallet): {}", .0))
    )]
    #[cfg_attr(
        target_os = "macos",
        error("{}", trf!("Trousseau de macOS : {}", "macOS Keychain: {}", .0))
    )]
    Keyring(#[from] keyring::Error),
    /// The failure of one restore that several callers waited for (`restoring.rs`).
    #[error(transparent)]
    Shared(std::sync::Arc<TidalError>),
}

pub type Result<T> = std::result::Result<T, TidalError>;

impl TidalError {
    /// Transient network failure (connect, DNS, timeout, reset, body cut short): the
    /// resource itself may be fine and trying again later makes sense (#238). An HTTP status,
    /// a redirect loop or a body that is not the expected JSON is not one.
    pub fn is_network(&self) -> bool {
        match self {
            Self::Http(e) => !(e.is_status() || e.is_builder() || e.is_redirect() || e.is_decode()),
            // No access token for now: nothing is known of the resource either.
            Self::AuthUnavailable { .. } => true,
            Self::Shared(e) => e.is_network(),
            _ => false,
        }
    }

    /// Rate limit, server error or network failure: the same request may work in a moment.
    pub fn is_for_now(&self) -> bool {
        self.is_network()
            || matches!(self, Self::Api { status, .. } if *status == 429 || *status >= 500)
    }

    /// Says nothing of the resource asked for: no session, or TIDAL does not answer for now. The
    /// next requests would most likely fail the same way.
    pub fn is_unanswered(&self) -> bool {
        match self {
            Self::NotLoggedIn => true,
            Self::Shared(e) => e.is_unanswered(),
            _ => self.is_for_now(),
        }
    }

    /// Whether a change that failed with this error may have been made all the same (#450): it
    /// was sent, and its answer never came, or came from a server in trouble.
    pub(super) fn leaves_doubt(&self) -> bool {
        match self {
            Self::Http(e) => !(e.is_connect() || e.is_builder()),
            Self::Api { status, .. } => *status >= 500,
            _ => false,
        }
    }
}

/// What follows a complete message: nothing without a detail, as for a proxy's page.
fn detail(message: &str) -> String {
    if message.is_empty() {
        String::new()
    } else {
        format!(" {message}")
    }
}

/// Failure of `.json()` on an answer: only a body that is not the expected JSON is `Decode`,
/// a body cut short by the network stays a network error (#238).
pub(super) fn json_error(path: &str, e: reqwest::Error) -> TidalError {
    if e.is_decode() {
        TidalError::Decode(format!("{path}: {}", e.without_url()))
    } else {
        e.into()
    }
}

/// The URL is stripped from the error: segment URLs are signed (`?token=…`) and the message
/// ends up in the logs and in toasts (gitea#144).
impl From<reqwest::Error> for TidalError {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e.without_url())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::TidalError;

    /// A network error on a signed URL keeps neither the URL nor its signature (gitea#144).
    #[tokio::test]
    async fn network_errors_drop_the_signed_url() {
        let raw = reqwest::Client::new()
            .get("http://127.0.0.1:9/segment.mp4?token=secret-signature")
            .timeout(Duration::from_millis(1))
            .send()
            .await
            .expect_err("1 ms timeout");
        assert!(raw.to_string().contains("secret-signature"), "{raw}");
        let message = TidalError::from(raw).to_string();
        assert!(!message.contains("secret-signature"), "{message}");
        assert!(!message.contains("127.0.0.1"), "{message}");
    }

    /// Connect and timeout failures are network errors; statuses, bad JSON or a refused
    /// stream are not (#238).
    #[tokio::test]
    async fn tells_network_errors_apart() {
        let client = reqwest::Client::new();
        let refused = client
            .get("http://127.0.0.1:9/")
            .send()
            .await
            .expect_err("nothing listens on port 9");
        let refused = TidalError::from(refused);
        assert!(refused.is_network());
        assert!(!refused.leaves_doubt(), "never sent");
        let timeout = client
            .get("http://127.0.0.1:9/")
            .timeout(Duration::from_millis(1))
            .send()
            .await
            .expect_err("1 ms timeout");
        assert!(TidalError::from(timeout).is_network());
        let not_json = serde_json::from_str::<u32>("x").expect_err("not JSON");
        assert!(!TidalError::Decode(not_json.to_string()).is_network());
        let api = TidalError::Api {
            status: 404,
            message: "not found".into(),
        };
        assert!(!api.is_network());
        assert!(!api.leaves_doubt());
        let gateway = TidalError::Api {
            status: 504,
            message: String::new(),
        };
        assert!(gateway.leaves_doubt());
        let unavailable = TidalError::AuthUnavailable {
            status: 403,
            message: String::new(),
        };
        assert!(unavailable.is_network());
        assert!(!unavailable.leaves_doubt(), "no token to send it with");
        assert!(unavailable.to_string().ends_with("(403)"));
        let unavailable = TidalError::AuthUnavailable {
            status: 503,
            message: "try later".into(),
        };
        assert!(unavailable.to_string().ends_with("(503) try later"));
        assert!(!TidalError::Drm("Widevine".into()).is_network());
    }
}
