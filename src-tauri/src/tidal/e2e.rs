//! End-to-end tests (#111): with the `e2e` feature, every request to a TIDAL host goes to the
//! local fake server of `e2e/` instead. `https://api.tidal.com/v1/search` becomes
//! `http://127.0.0.1:<port>/api.tidal.com/v1/search`. Without the feature, URLs are untouched.
//!
//! The server comes from `SEAGLASS_E2E_SERVER` (`http://127.0.0.1:<port>`) and must be a
//! loopback address: a test build never talks to TIDAL, even with a wrong variable.

/// Address of the request: the real one, or the fake server's under `e2e`.
#[cfg(not(feature = "e2e"))]
#[inline]
pub(super) fn route(url: String) -> String {
    url
}

#[cfg(feature = "e2e")]
pub(super) fn route(url: String) -> String {
    let rest = url.strip_prefix("https://").unwrap_or(&url);
    format!("{}/{rest}", server())
}

/// Address under which `raw.rs` builds the covers: TIDAL's (`IMAGE_URL`), or the fake server's under
/// `e2e` (the demo app has covers, `e2e/demo/`).
#[cfg(not(feature = "e2e"))]
#[inline]
pub(super) fn images() -> &'static str {
    super::raw::IMAGE_URL
}

#[cfg(feature = "e2e")]
pub(super) fn images() -> &'static str {
    static IMAGES: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    IMAGES.get_or_init(|| route(super::raw::IMAGE_URL.to_owned()))
}

#[cfg(feature = "e2e")]
const SERVER_ENV: &str = "SEAGLASS_E2E_SERVER";
/// Discard port: a request without a valid server fails at once instead of reaching TIDAL.
#[cfg(feature = "e2e")]
const NOWHERE: &str = "http://127.0.0.1:9";

#[cfg(feature = "e2e")]
fn server() -> &'static str {
    static SERVER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SERVER.get_or_init(|| {
        let value = std::env::var(SERVER_ENV).unwrap_or_default();
        loopback(&value).unwrap_or_else(|| {
            tracing::error!("{SERVER_ENV} missing or not a loopback http address");
            NOWHERE.to_owned()
        })
    })
}

/// `http://127.0.0.1:<port>` without a trailing slash, or `None`.
#[cfg(any(feature = "e2e", test))]
fn loopback(value: &str) -> Option<String> {
    let value = value.trim().trim_end_matches('/');
    let port = value.strip_prefix("http://127.0.0.1:")?;
    port.parse::<u16>().ok().filter(|p| *p != 0)?;
    Some(value.to_owned())
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;

    use super::super::api::RawPlayback;
    use super::super::manifest;
    use super::super::raw::{RawAlbumFull, RawArtistFull, RawHome, RawSearch, RawTrack};
    use super::loopback;

    /// A fixture of the fake server (`e2e/fixtures/`), read with the app's own raw types.
    fn fixture<T: DeserializeOwned>(name: &str) -> T {
        let path = format!("{}/../e2e/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}.json: {e}"))
    }

    /// The fake server cannot drift from the parser: a fixture that no longer matches the
    /// raw formats fails here, before the end-to-end run.
    #[test]
    fn fixtures_match_the_raw_formats() {
        let tracks: Vec<RawTrack> = fixture("tracks");
        assert_eq!(tracks.len(), 3);
        assert!(tracks.into_iter().all(|t| t.into_track().is_some()));
        let album: RawAlbumFull = fixture("album");
        assert_eq!(album.number_of_tracks, Some(3));
        let _: RawArtistFull = fixture("artist");
        let search: RawSearch = fixture("search");
        assert_eq!(search.tracks.items.len(), 3);
        let home: RawHome = fixture("home");
        assert_eq!(home.items[0].items.len(), 2);
        let _: RawPlayback = fixture("playback");
        let playback: serde_json::Value = fixture("playback");
        let field = |name| playback[name].as_str().unwrap();
        assert!(manifest::decode(field("manifestMimeType"), field("manifest")).is_ok());
    }

    #[test]
    fn only_a_loopback_http_server_is_accepted() {
        assert_eq!(
            loopback("http://127.0.0.1:4810/").as_deref(),
            Some("http://127.0.0.1:4810")
        );
        for bad in [
            "",
            "https://127.0.0.1:4810",
            "http://api.tidal.com:80",
            "http://127.0.0.1.evil.com:80",
            "http://127.0.0.1:0",
            "http://127.0.0.1:x",
            "http://127.0.0.1:4810/path",
        ] {
            assert_eq!(loopback(bad), None, "{bad}");
        }
    }
}
