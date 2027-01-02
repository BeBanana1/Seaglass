//! TIDAL HTTP client: tracks and streams. The session (sign-in, token refresh) is in
//! `session.rs`, the authenticated requests in `request.rs`, the catalog endpoints (albums,
//! artists, playlists, favorites, home) in `catalog.rs` and the raw JSON formats in `raw.rs`.
//!
//! Endpoints checked with the spike: `sessions`, `tracks/{id}`,
//! `tracks/{id}/playbackinfopostpaywall`.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::Deserialize;
use tokio::sync::{Mutex, Notify, RwLock, watch};

use super::auth::ClientCredentials;
use super::backoff::Backoff;
use super::cache::TrackCache;
use super::hires::HiresCache;
use super::likes::Likes;
use super::manifest;
use super::models::{
    AudioQuality, PlaybackSession, ReplayGain, Stream, StreamFormat, StreamUse, Track, TrackId,
};
use super::playlist::PlaylistCache;
use super::raw::RawTrack;
pub(super) use super::request::Call;
use super::session::AuthState;
use super::{Result, TidalError};

pub(super) const API_V1: &str = "https://api.tidal.com/v1/";
pub(super) const API_V2: &str = "https://api.tidal.com/v2/";
/// Official API (JSON:API), accepted with the PKCE client's token (checked on 2026-11-05,
/// gitea#196).
pub(super) const OPEN_API: &str = "https://openapi.tidal.com/v2/";
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 12; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/91.0.4472.114 Safari/537.36";
/// Maximum size read from an init segment to look for DRM in it.
const INIT_PROBE_BYTES: usize = 256 * 1024;

pub struct TidalClient {
    pub(super) http: reqwest::Client,
    pub(super) creds: ClientCredentials,
    pub(super) auth: RwLock<Option<AuthState>>,
    /// One token refresh at a time, without holding `auth` during the request (#534).
    pub(super) refreshing: Mutex<()>,
    /// The stored session was read: installed, refused, or there was none.
    pub(super) restored: AtomicBool,
    pub(super) restoring: super::restoring::Restoring,
    /// Sign-ins, sign-outs and sessions lost, changed under `auth`'s write lock: a restore started
    /// before one of them must not install its session after it (#310), and what is tied to the
    /// account follows it (`TidalClient::account_changes`).
    pub(super) account_changes: watch::Sender<u64>,
    /// Signaled when TIDAL refuses the refresh along the way (gitea#259).
    pub(super) session_lost: Notify,
    /// Sessions installed since launch (`TidalClient::sign_ins`).
    pub(super) sign_ins: watch::Sender<u64>,
    pub cache: TrackCache,
    pub(super) hires: HiresCache,
    pub(super) likes: Likes,
    pub(super) likes_lock: tokio::sync::Mutex<()>,
    /// Ids of "Save for later" (gitea#196), same sets as the favorites.
    pub(super) later: Likes,
    pub(super) later_lock: tokio::sync::Mutex<()>,
    /// Blocked tracks and artists (gitea#334), to filter mixes and radios.
    pub(super) blocks: super::blocks::Blocks,
    pub(super) blocks_lock: tokio::sync::Mutex<()>,
    /// Tracks known to be playable or not, kept for the session (gitea#383).
    pub(super) availability: super::availability::Availability,
    pub(super) playlists: PlaylistCache,
    pub(super) versions: super::versions::PlaylistVersions,
    pub(super) home: super::home::HomeCache,
    /// Personal TIDAL Rewind link seen in the home feed (#129).
    pub(super) rewind: super::rewind::RewindState,
    /// Recent releases of the followed artists (gitea#415).
    pub(super) releases: super::releases::ReleasesCache,
    /// Pause shared by all requests after a 429 (#37).
    pub(super) backoff: Backoff,
}

impl TidalClient {
    pub fn new() -> Result<Self> {
        Self::with(ClientCredentials::load()?)
    }

    pub(super) fn with(creds: ClientCredentials) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            // Plain http only towards the local fake server of the end-to-end tests (#111).
            .https_only(!cfg!(feature = "e2e"))
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self {
            http,
            creds,
            auth: RwLock::new(None),
            refreshing: Mutex::new(()),
            restored: AtomicBool::new(false),
            restoring: Default::default(),
            account_changes: watch::Sender::new(0),
            session_lost: Notify::new(),
            sign_ins: watch::Sender::new(0),
            cache: TrackCache::default(),
            hires: HiresCache::default(),
            likes: Likes::default(),
            likes_lock: tokio::sync::Mutex::new(()),
            later: Likes::default(),
            later_lock: tokio::sync::Mutex::new(()),
            blocks: Default::default(),
            blocks_lock: tokio::sync::Mutex::new(()),
            availability: Default::default(),
            playlists: PlaylistCache::default(),
            versions: Default::default(),
            home: Default::default(),
            rewind: Default::default(),
            releases: Default::default(),
            backoff: Backoff::default(),
        })
    }

    /// Signed out for good: every request fails at once, without the network nor the stored
    /// session of this computer (which `with` alone would restore).
    #[cfg(all(test, desktop))]
    pub(crate) fn signed_out() -> Self {
        let client = Self::with(ClientCredentials::none()).expect("HTTP client");
        client
            .restored
            .store(true, std::sync::atomic::Ordering::SeqCst);
        client
    }

    /// `track` is in the cache, as if already read.
    #[cfg(all(test, desktop))]
    pub(crate) fn already_read(&self, track: &Track) {
        self.cache.insert_all([track]);
    }

    /// Metadata of a track, from the cache if possible.
    pub async fn track(&self, id: TrackId) -> Result<Track> {
        if let Some(track) = self.cache.get(id) {
            return Ok(track);
        }
        let raw: RawTrack = self.get(&format!("tracks/{id}"), &[]).await?;
        let track = raw
            .into_track()
            .ok_or_else(|| TidalError::Decode(format!("track {id} without an album")))?;
        self.cache.insert_all([&track]);
        Ok(track)
    }

    /// Requests a stream and refuses any encrypted stream (manifest or init segment).
    /// Each request opens its own streaming session, reported by the play log once the
    /// stream is heard (#34).
    pub async fn stream(
        &self,
        id: TrackId,
        quality: AudioQuality,
        use_: StreamUse,
    ) -> Result<Stream> {
        let session_id = super::playlog::new_uuid();
        let fetch = Fetch {
            session_id: &session_id,
            prefetch: use_ == StreamUse::Preload,
        };
        let (raw, decoded) = self.playback(id, quality, Some(fetch)).await?;
        for init_url in &decoded.init_urls {
            self.check_init_segment(init_url).await?;
        }
        Ok(Stream {
            format: stream_format(&raw, &decoded),
            source: decoded.source,
            gain: ReplayGain {
                track_gain: raw.track_replay_gain,
                track_peak: raw.track_peak_amplitude,
                album_gain: raw.album_replay_gain,
                album_peak: raw.album_peak_amplitude,
            },
            session: PlaybackSession {
                id: session_id,
                requested: id,
                served: raw.track_id.map_or(id, TrackId),
                presentation: raw.asset_presentation.unwrap_or_else(|| "FULL".to_owned()),
                audio_mode: raw.audio_mode,
                quality: raw.audio_quality,
            },
        })
    }

    /// Format served for `id`, without reading the stream: used to offer a hi-res edition
    /// (gitea#59).
    pub async fn playback_format(
        &self,
        id: TrackId,
        quality: AudioQuality,
    ) -> Result<StreamFormat> {
        let (raw, decoded) = self.playback(id, quality, None).await?;
        Ok(stream_format(&raw, &decoded))
    }

    /// `playbackinfopostpaywall` and its decoded manifest (refused if it declares DRM). The
    /// init segment is not read: `stream` checks it before any playback. `fetch` only for a
    /// stream that may be played (#34): without it, nothing is reported.
    pub(super) async fn playback(
        &self,
        id: TrackId,
        quality: AudioQuality,
        fetch: Option<Fetch<'_>>,
    ) -> Result<(RawPlayback, manifest::Decoded)> {
        let path = format!("tracks/{id}/playbackinfopostpaywall");
        let query = [
            ("playbackmode", "STREAM".to_owned()),
            ("audioquality", quality.as_api_str().to_owned()),
            ("assetpresentation", "FULL".to_owned()),
        ];
        let mut headers = Vec::new();
        if let Some(fetch) = fetch {
            headers.push(("x-tidal-streamingsessionid", fetch.session_id));
            if fetch.prefetch {
                headers.push(("x-tidal-prefetch", "true"));
            }
        }
        let raw: RawPlayback = self
            .call(&Call {
                headers: &headers,
                ..Call::get(API_V1, &path, &query)
            })
            .await?
            .json()
            .await
            .map_err(|e| super::json_error(&path, e))?;
        let decoded = manifest::decode(&raw.manifest_mime_type, &raw.manifest)?;
        Ok((raw, decoded))
    }

    async fn check_init_segment(&self, url: &str) -> Result<()> {
        let mut resp = self.http.get(url).send().await?.error_for_status()?;
        let mut head = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            head.extend_from_slice(&chunk);
            if head.len() >= INIT_PROBE_BYTES {
                break;
            }
        }
        match manifest::find_init_drm_box(&head) {
            Some(b) => Err(TidalError::Drm(format!("{b} box in the init segment"))),
            None => Ok(()),
        }
    }
}

/// Streaming session sent with a stream request that may be played (#34).
#[derive(Clone, Copy)]
pub(super) struct Fetch<'a> {
    pub session_id: &'a str,
    /// Preloaded for gapless, not played yet (`x-tidal-prefetch`).
    pub prefetch: bool,
}

// --- Raw JSON formats -----------------------------------------------------------------

/// Answer of `playbackinfopostpaywall` (checked on 2026-10-30): the ReplayGain gains and
/// peaks are there too, read by the track info (gitea#3).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawPlayback {
    /// Track actually served, reported in the play log (#34).
    track_id: Option<u64>,
    asset_presentation: Option<String>,
    audio_mode: Option<String>,
    audio_quality: AudioQuality,
    manifest_mime_type: String,
    manifest: String,
    bit_depth: Option<u8>,
    sample_rate: Option<u32>,
    pub track_replay_gain: Option<f64>,
    pub track_peak_amplitude: Option<f64>,
    pub album_replay_gain: Option<f64>,
    pub album_peak_amplitude: Option<f64>,
}

pub(super) fn stream_format(raw: &RawPlayback, decoded: &manifest::Decoded) -> StreamFormat {
    StreamFormat {
        quality: raw.audio_quality,
        codec: decoded.codec.clone(),
        bit_depth: raw.bit_depth,
        sample_rate: raw.sample_rate,
        bitrate: decoded.bitrate,
        hires_edition: None,
    }
}
