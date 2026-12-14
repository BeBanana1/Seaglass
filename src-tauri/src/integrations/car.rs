//! Android Auto (#204): the library the car browses, and what it plays.
//!
//! The Kotlin service (`PlaybackService.kt`, a Media3 `MediaLibraryService`) only translates:
//! each request of the car comes here through the session's actions (`browse`, `carPlay`),
//! and the answer goes back through `Bridge` (`browseResult`, `carPlayResult`,
//! `carLibraryChanged`). The tree is root → "Pins" tab → a pin → its tracks, preceded by a
//! "Shuffle" entry when the pin is not empty. A pin's tracks are read by the same commands as
//! its page, in the list's default order (playlist position, newest liked tracks first): the
//! sort remembered on the phone needs the UI's collation.
//!
//! Media ids are built and parsed here only; they come back from outside, so a played id is
//! only accepted for a pin of the settings and a track of its list. A short-lived cache of
//! recently browsed pins avoids fetching the whole list again when the user taps a track. The
//! tree logic is tested on the desktop.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::commands::settings::pins::Pin;
use crate::i18n::tr;
use crate::player::PlaySource;
use crate::tidal::models::Track;

/// Entries of a list sent to the car: Android Auto shows only a few hundred anyway, and the
/// list crosses JNI as JSON. Playing an entry still plays the whole list.
const MAX_ITEMS: usize = 500;

/// How long a browsed pin's track ids are kept for an immediate tap in the car.
const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const CACHE_MAX_PINS: usize = 8;

const ROOT: &str = "root";
const PINS: &str = "pins";

/// A node of the tree, from a media id.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Root,
    Pins,
    Pin(String),
}

/// What a played media id asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// The whole pin, shuffled.
    Shuffle(String),
    /// The pin's list, from this track.
    Track(String, u64),
}

impl Node {
    fn parse(id: &str) -> Option<Self> {
        match id {
            ROOT => Some(Self::Root),
            PINS => Some(Self::Pins),
            _ => id
                .strip_prefix("pin/")
                .filter(|key| valid_key(key))
                .map(|key| Self::Pin(key.to_owned())),
        }
    }
}

impl Target {
    fn parse(id: &str) -> Option<Self> {
        if let Some(key) = id.strip_prefix("shuffle/") {
            return valid_key(key).then(|| Self::Shuffle(key.to_owned()));
        }
        let (key, track) = id.strip_prefix("track/")?.rsplit_once('/')?;
        let track = track.parse().ok()?;
        valid_key(key).then(|| Self::Track(key.to_owned(), track))
    }

    fn key(&self) -> &str {
        match self {
            Self::Shuffle(key) | Self::Track(key, _) => key,
        }
    }
}

/// A pin key as `Pin::key` makes them: uuid, mix id, `liked-tracks`, `later`, smart list.
/// Only compared with the settings' pins afterwards.
fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Error categories mapped to Media3 `SessionError` codes on the Kotlin side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorCode {
    Auth,
    Io,
    BadValue,
    Unknown,
}

impl ErrorCode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Io => "io",
            Self::BadValue => "badValue",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CarError {
    code: ErrorCode,
    message: String,
}

impl CarError {
    fn auth(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Auth,
            message: message.into(),
        }
    }

    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn io(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Io,
            message: message.into(),
        }
    }

    fn bad_value(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::BadValue,
            message: message.into(),
        }
    }

    fn unknown(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Unknown,
            message: message.into(),
        }
    }
}

/// Role of an item in Android Auto's tree, so Kotlin picks the right `MediaMetadata` type
/// and fallback vector icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum ItemKind {
    Tab,
    Pin,
    Shuffle,
    Track,
}

/// An entry of the car's list (`MediaItem` on the Kotlin side).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    kind: ItemKind,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artwork_url: Option<String>,
    browsable: bool,
    playable: bool,
}

/// Root's children: Android Auto shows them as tabs (4 at most).
fn root_items() -> Vec<Item> {
    vec![Item {
        id: PINS.into(),
        kind: ItemKind::Tab,
        title: tr("Épingles", "Pins").into(),
        subtitle: None,
        album: None,
        artwork_url: None,
        browsable: true,
        playable: false,
    }]
}

fn pin_items(pins: &[Pin]) -> Vec<Item> {
    pins.iter()
        .take(MAX_ITEMS)
        .map(|pin| Item {
            id: format!("pin/{}", pin.key()),
            kind: ItemKind::Pin,
            title: crate::commands::shortcuts::label(pin),
            subtitle: None,
            album: None,
            artwork_url: None,
            browsable: true,
            playable: false,
        })
        .collect()
}

/// A pin's list: "Shuffle" first, then its tracks. An empty pin stays empty instead of
/// offering a broken "Shuffle" entry.
fn track_items(key: &str, tracks: &[Track]) -> Vec<Item> {
    if tracks.is_empty() {
        return Vec::new();
    }
    let shuffle = Item {
        id: format!("shuffle/{key}"),
        kind: ItemKind::Shuffle,
        title: tr("Lecture aléatoire", "Shuffle").into(),
        subtitle: None,
        album: None,
        artwork_url: None,
        browsable: false,
        playable: true,
    };
    std::iter::once(shuffle)
        .chain(tracks.iter().take(MAX_ITEMS - 1).map(|t| {
            let album = (!t.album.title.is_empty()).then(|| t.album.title.clone());
            Item {
                id: format!("track/{key}/{}", t.id.0),
                kind: ItemKind::Track,
                title: match &t.version {
                    Some(v) if !v.is_empty() => format!("{} ({v})", t.title),
                    _ => t.title.clone(),
                },
                subtitle: Some(
                    t.artists
                        .iter()
                        .map(|a| a.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                album,
                artwork_url: t.album.cover_url.clone(),
                browsable: false,
                playable: true,
            }
        }))
        .collect()
}

/// "Played from" of a pin, as `pinSource` in `src/lib/pins.ts`.
fn source(pin: &Pin) -> PlaySource {
    let label = || crate::commands::shortcuts::label(pin);
    match pin {
        Pin::Playlist { uuid, .. } => PlaySource::Playlist {
            uuid: uuid.clone(),
            title: label(),
        },
        Pin::Mix { id, .. } => PlaySource::Mix {
            id: id.clone(),
            title: label(),
        },
        Pin::LikedTracks => PlaySource::LikedTracks,
        Pin::Later => PlaySource::Later,
        Pin::Smart { list } => PlaySource::Smart { list: *list },
        Pin::CustomSmart { id, .. } => PlaySource::CustomSmart {
            id: id.clone(),
            title: label(),
        },
    }
}

/// Arguments of `Bridge.browseResult`: the items, or the typed error to show in the car.
fn result_args(request: &str, result: Result<Vec<Item>, CarError>) -> serde_json::Value {
    match result {
        Ok(items) => serde_json::json!({ "request": request, "items": items }),
        Err(err) => serde_json::json!({
            "request": request,
            "error": err.message,
            "code": err.code.as_str(),
        }),
    }
}

/// Arguments of `Bridge.carPlayResult`: confirmation or typed error.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn play_result_args(request: &str, result: Result<(), CarError>) -> serde_json::Value {
    match result {
        Ok(()) => serde_json::json!({ "request": request, "ok": true }),
        Err(err) => serde_json::json!({
            "request": request,
            "error": err.message,
            "code": err.code.as_str(),
        }),
    }
}

/// What `play_tracks` receives for a target: ids, start, shuffle. `None`: the track is no
/// longer in the list.
fn play_args_ids(target: &Target, ids: &[u64]) -> Option<(Vec<u64>, usize, Option<bool>)> {
    match target {
        Target::Shuffle(_) => (!ids.is_empty()).then(|| (ids.to_vec(), 0, Some(true))),
        // Like a tap on a row: the shuffle mode stays as it is.
        Target::Track(_, id) => {
            let start = ids.iter().position(|t| t == id)?;
            Some((ids.to_vec(), start, None))
        }
    }
}

fn play_args(target: &Target, tracks: &[Track]) -> Option<(Vec<u64>, usize, Option<bool>)> {
    let ids: Vec<u64> = tracks.iter().map(|t| t.id.0).collect();
    play_args_ids(target, &ids)
}

#[derive(Debug, Clone)]
struct CachedPin {
    key: String,
    ids: Vec<u64>,
    at: Instant,
}

static PIN_CACHE: Mutex<Vec<CachedPin>> = Mutex::new(Vec::new());

fn cache_put(entries: &mut Vec<CachedPin>, key: String, ids: Vec<u64>, now: Instant) {
    entries.retain(|e| e.key != key && now.saturating_duration_since(e.at) <= CACHE_TTL);
    entries.push(CachedPin { key, ids, at: now });
    if entries.len() > CACHE_MAX_PINS {
        let drop = entries.len() - CACHE_MAX_PINS;
        entries.drain(0..drop);
    }
}

fn cache_get(entries: &mut Vec<CachedPin>, key: &str, now: Instant) -> Option<Vec<u64>> {
    entries.retain(|e| now.saturating_duration_since(e.at) <= CACHE_TTL);
    entries.iter().find(|e| e.key == key).map(|e| e.ids.clone())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn remember_pin(key: &str, tracks: &[Track]) {
    let ids: Vec<u64> = tracks.iter().map(|t| t.id.0).collect();
    if let Ok(mut entries) = PIN_CACHE.lock() {
        cache_put(&mut entries, key.to_owned(), ids, Instant::now());
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn cached_pin(key: &str) -> Option<Vec<u64>> {
    PIN_CACHE
        .lock()
        .ok()
        .and_then(|mut entries| cache_get(&mut entries, key, Instant::now()))
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn clear_cache() {
    if let Ok(mut entries) = PIN_CACHE.lock() {
        entries.clear();
    }
}

/// Ensures the backend state is ready and a TIDAL session is active (restoring the stored
/// refresh token if the WebView has not checked auth yet).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn ensure_signed_in(app: &tauri::AppHandle) -> Result<(), CarError> {
    use tauri::Manager;

    let Some(state) = app.try_state::<crate::AppState>() else {
        return Err(CarError::unknown(tr(
            "Seaglass démarre…",
            "Seaglass is starting…",
        )));
    };
    match state.tidal.current_session().await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(CarError::auth(tr(
            "Connectez-vous sur votre téléphone",
            "Sign in on your phone",
        ))),
        Err(e) => Err(CarError {
            code: if e.is_network() {
                ErrorCode::Io
            } else {
                ErrorCode::Auth
            },
            message: crate::commands::err(e),
        }),
    }
}

/// The pin's tracks, read by the same commands as its page (content filter, snapshots).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn tracks_of(app: &tauri::AppHandle, pin: &Pin) -> Result<Vec<Track>, CarError> {
    use crate::commands::{catalog, custom_smart_lists, later, smart_lists};
    use crate::tidal::models::LaterItem;
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let entries = |list: Vec<crate::tidal::models::TrackEntry>| -> Vec<Track> {
        list.into_iter().map(|e| e.track).collect()
    };
    let tracks = match pin {
        Pin::Playlist { uuid, .. } => catalog::playlist(state, uuid.clone(), None)
            .await
            .map_err(CarError::io)?
            .map(|page| entries(page.tracks))
            .unwrap_or_default(),
        Pin::Mix { id, .. } => {
            catalog::mix(state, id.clone())
                .await
                .map_err(CarError::io)?
                .tracks
        }
        Pin::LikedTracks => entries(
            catalog::library_tracks(app.clone(), state)
                .await
                .map_err(CarError::io)?
                .items,
        ),
        Pin::Later => later::save_for_later(app.clone(), state)
            .await
            .map_err(CarError::io)?
            .items
            .into_iter()
            .filter_map(|item| match item {
                LaterItem::Track(entry) => Some(entry.track),
                _ => None,
            })
            .collect(),
        Pin::Smart { list } => smart_lists::smart_list(state, *list)
            .await
            .map_err(CarError::io)?,
        Pin::CustomSmart { id, .. } => {
            custom_smart_lists::custom_smart_list_tracks(state, id.clone())
                .await
                .map_err(CarError::io)?
        }
    };
    Ok(tracks)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn pins(app: &tauri::AppHandle) -> Result<Vec<Pin>, CarError> {
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    Ok(crate::commands::settings::load(&state).pins)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn find(pins: Vec<Pin>, key: &str) -> Result<Pin, CarError> {
    pins.into_iter()
        .find(|pin| pin.key() == key)
        .ok_or_else(|| CarError::bad_value(tr("Épingle introuvable", "Pin not found")))
}

/// Children of `parent`, sent back to the car.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn children(app: &tauri::AppHandle, parent: &str) -> Result<Vec<Item>, CarError> {
    ensure_signed_in(app).await?;
    match Node::parse(parent) {
        Some(Node::Root) => Ok(root_items()),
        Some(Node::Pins) => {
            let list = pins(app)?;
            if list.is_empty() {
                return Err(CarError::unknown(tr(
                    "Épinglez des playlists dans Seaglass",
                    "Pin playlists in Seaglass",
                )));
            }
            Ok(pin_items(&list))
        }
        Some(Node::Pin(key)) => {
            let pin = find(pins(app)?, &key)?;
            let tracks = tracks_of(app, &pin).await?;
            remember_pin(&key, &tracks);
            Ok(track_items(&key, &tracks))
        }
        None => Err(CarError::bad_value(tr(
            "Élément introuvable",
            "Item not found",
        ))),
    }
}

/// Plays a media id chosen in the car: the pin's whole list, like its page's Play button.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn play_id(app: &tauri::AppHandle, id: &str) -> Result<(), CarError> {
    use tauri::Manager;

    ensure_signed_in(app).await?;
    let target = Target::parse(id)
        .ok_or_else(|| CarError::bad_value(tr("Élément introuvable", "Item not found")))?;
    let pin = find(pins(app)?, target.key())?;
    let cached = cached_pin(target.key()).and_then(|ids| play_args_ids(&target, &ids));
    let (ids, start, shuffle) = match cached {
        Some(args) => args,
        None => {
            let tracks = tracks_of(app, &pin).await?;
            remember_pin(target.key(), &tracks);
            play_args(&target, &tracks)
                .ok_or_else(|| CarError::bad_value(tr("Titre introuvable", "Track not found")))?
        }
    };
    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let remote = app
        .try_state::<crate::handoff::remote::RemoteControlState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    crate::commands::player::play_tracks(
        app.clone(),
        state,
        remote,
        ids,
        start,
        shuffle,
        Some(source(&pin)),
    )
    .await
    .map_err(CarError::unknown)
}

/// `browse` action of the session: answers through `Bridge.browseResult`.
#[cfg(target_os = "android")]
pub fn browse(app: &tauri::AppHandle, request: String, parent: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = children(&app, &parent).await;
        if let Err(e) = &result {
            tracing::warn!("car library not listed: {}", e.message);
        }
        if let Err(e) = tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>(
            "browseResult",
            result_args(&request, result),
        )
        .await
        {
            tracing::warn!("car library not sent: {e}");
        }
    });
}

/// `carPlay` action of the session: answers through `Bridge.carPlayResult`.
#[cfg(target_os = "android")]
pub fn play(app: &tauri::AppHandle, request: String, id: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = play_id(&app, &id).await;
        if let Err(e) = &result {
            tracing::warn!("car selection not played: {}", e.message);
        }
        if let Err(e) = tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>(
            "carPlayResult",
            play_result_args(&request, result),
        )
        .await
        {
            tracing::warn!("car play result not sent: {e}");
        }
    });
}

/// Clears the short-lived pin cache and tells Android Auto to reload `parent`.
#[cfg(target_os = "android")]
pub fn notify_changed(parent: &'static str) {
    clear_cache();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>(
            "carLibraryChanged",
            serde_json::json!({ "parent": parent }),
        )
        .await
        {
            tracing::warn!("car library refresh not sent: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SmartList;

    const UUID: &str = "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5b";

    fn track(id: u64, title: &str, version: Option<&str>) -> Track {
        track_with_album(id, title, version, "Album")
    }

    fn track_with_album(id: u64, title: &str, version: Option<&str>, album: &str) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "title": title,
            "version": version,
            "duration": 200,
            "artists": [{"id": 1, "name": "A"}, {"id": 2, "name": "B"}],
            "album": {"id": 9, "title": album, "coverUrl": "https://resources.tidal.com/c/320x320.jpg"},
            "explicit": false,
            "hires": false,
        }))
        .unwrap_or_else(|e| panic!("track fixture: {e}"))
    }

    #[test]
    fn nodes_are_parsed() {
        assert_eq!(Node::parse("root"), Some(Node::Root));
        assert_eq!(Node::parse("pins"), Some(Node::Pins));
        assert_eq!(
            Node::parse(&format!("pin/{UUID}")),
            Some(Node::Pin(UUID.into()))
        );
        assert_eq!(
            Node::parse("pin/liked-tracks"),
            Some(Node::Pin("liked-tracks".into()))
        );
        for bad in ["", "pin/", "pin/../x", "pin/a b", "track/later/1", "other"] {
            assert_eq!(Node::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn targets_are_parsed() {
        assert_eq!(
            Target::parse("shuffle/later"),
            Some(Target::Shuffle("later".into()))
        );
        assert_eq!(
            Target::parse(&format!("track/{UUID}/97320484")),
            Some(Target::Track(UUID.into(), 97_320_484))
        );
        for bad in [
            "shuffle/",
            "track/later",
            "track/later/x",
            "track//1",
            "track/a/b/1",
            "pin/later",
            "track/later/-1",
        ] {
            assert_eq!(Target::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn root_has_the_pins_tab() {
        let items = root_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "pins");
        assert_eq!(items[0].kind, ItemKind::Tab);
        assert!(items[0].browsable && !items[0].playable);
    }

    #[test]
    fn pins_become_browsable_entries() {
        let pins = [
            Pin::Playlist {
                uuid: UUID.into(),
                title: "Soir".into(),
            },
            Pin::LikedTracks,
            Pin::Smart {
                list: SmartList::OnRepeat,
            },
        ];
        let items = pin_items(&pins);
        let ids: Vec<_> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                format!("pin/{UUID}").as_str(),
                "pin/liked-tracks",
                "pin/smart-on-repeat"
            ]
        );
        assert_eq!(items[0].title, "Soir");
        assert!(items.iter().all(|i| i.kind == ItemKind::Pin));
        assert!(items.iter().all(|i| i.browsable && !i.playable));
        // Every id given to the car is read back.
        for item in &items {
            assert!(Node::parse(&item.id).is_some(), "{}", item.id);
        }
    }

    #[test]
    fn a_pin_lists_shuffle_then_its_tracks() {
        let tracks = [
            track(5, "Time", None),
            track_with_album(7, "Money", Some("Remastered"), ""),
        ];
        let items = track_items("later", &tracks);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].id, "shuffle/later");
        assert_eq!(items[0].kind, ItemKind::Shuffle);
        assert_eq!(items[1].id, "track/later/5");
        assert_eq!(items[1].kind, ItemKind::Track);
        assert_eq!(items[1].subtitle.as_deref(), Some("A, B"));
        assert_eq!(items[1].album.as_deref(), Some("Album"));
        assert_eq!(
            items[1].artwork_url.as_deref(),
            Some("https://resources.tidal.com/c/320x320.jpg")
        );
        assert_eq!(items[2].title, "Money (Remastered)");
        assert_eq!(items[2].album, None);
        assert!(items.iter().all(|i| i.playable && !i.browsable));
        for item in &items {
            assert!(Target::parse(&item.id).is_some(), "{}", item.id);
        }
    }

    #[test]
    fn empty_pin_has_no_shuffle_entry() {
        assert!(track_items("later", &[]).is_empty());
    }

    #[test]
    fn long_lists_are_cut_for_the_car() {
        let tracks: Vec<Track> = (0..800).map(|i| track(i, "T", None)).collect();
        assert_eq!(track_items("later", &tracks).len(), MAX_ITEMS);
    }

    #[test]
    fn playing_starts_at_the_chosen_track() {
        let tracks = [
            track(5, "a", None),
            track(7, "b", None),
            track(9, "c", None),
        ];
        assert_eq!(
            play_args(&Target::Track("later".into(), 7), &tracks),
            Some((vec![5, 7, 9], 1, None))
        );
        assert_eq!(
            play_args(&Target::Shuffle("later".into()), &tracks),
            Some((vec![5, 7, 9], 0, Some(true)))
        );
        // Removed from the list since the car listed it.
        assert_eq!(play_args(&Target::Track("later".into(), 8), &tracks), None);
        assert_eq!(play_args(&Target::Shuffle("later".into()), &[]), None);
    }

    #[test]
    fn pin_cache_expires_updates_and_evicts() {
        let mut cache = Vec::new();
        let t0 = Instant::now();
        cache_put(&mut cache, "a".into(), vec![1, 2], t0);
        assert_eq!(
            cache_get(&mut cache, "a", t0 + Duration::from_secs(60)),
            Some(vec![1, 2])
        );
        // Overwrite keeps a single entry for the same key.
        cache_put(
            &mut cache,
            "a".into(),
            vec![3, 4],
            t0 + Duration::from_secs(10),
        );
        assert_eq!(cache.len(), 1);
        assert_eq!(
            cache_get(&mut cache, "a", t0 + Duration::from_secs(20)),
            Some(vec![3, 4])
        );
        // Expired past TTL.
        assert_eq!(
            cache_get(&mut cache, "a", t0 + CACHE_TTL + Duration::from_secs(11)),
            None
        );
        assert!(cache.is_empty());

        // Eviction beyond CACHE_MAX_PINS.
        let t1 = t0 + CACHE_TTL + Duration::from_secs(20);
        for i in 0..(CACHE_MAX_PINS + 2) {
            cache_put(&mut cache, format!("k{i}"), vec![i as u64], t1);
        }
        assert_eq!(cache.len(), CACHE_MAX_PINS);
        assert_eq!(cache_get(&mut cache, "k0", t1), None);
        assert_eq!(cache_get(&mut cache, "k1", t1), None);
        assert_eq!(cache_get(&mut cache, "k2", t1), Some(vec![2]));
    }

    #[test]
    fn sources_follow_the_pin() {
        assert_eq!(source(&Pin::LikedTracks), PlaySource::LikedTracks);
        assert_eq!(
            source(&Pin::Mix {
                id: "0abc".into(),
                title: String::new()
            }),
            PlaySource::Mix {
                id: "0abc".into(),
                title: "Mix".into()
            }
        );
        // A source that `play_tracks` keeps (the label is never empty).
        let pin = Pin::Playlist {
            uuid: UUID.into(),
            title: "Soir".into(),
        };
        assert!(source(&pin).sanitize(|_| true).is_some());
    }

    #[test]
    fn results_carry_items_or_a_typed_error() {
        let ok = result_args("3", Ok(root_items()));
        assert_eq!(ok["request"], "3");
        assert_eq!(ok["items"][0]["id"], "pins");
        assert_eq!(ok["items"][0]["kind"], "tab");
        assert_eq!(ok["items"][0]["browsable"], true);
        assert!(ok["items"][0].get("subtitle").is_none());

        assert_eq!(
            result_args("4", Err(CarError::auth("sign in"))),
            serde_json::json!({ "request": "4", "error": "sign in", "code": "auth" })
        );
        assert_eq!(
            result_args("5", Err(CarError::io("offline"))),
            serde_json::json!({ "request": "5", "error": "offline", "code": "io" })
        );
        assert_eq!(
            result_args("6", Err(CarError::bad_value("missing"))),
            serde_json::json!({ "request": "6", "error": "missing", "code": "badValue" })
        );
        assert_eq!(
            result_args("7", Err(CarError::unknown("empty"))),
            serde_json::json!({ "request": "7", "error": "empty", "code": "unknown" })
        );

        assert_eq!(
            play_result_args("8", Ok(())),
            serde_json::json!({ "request": "8", "ok": true })
        );
        assert_eq!(
            play_result_args("9", Err(CarError::auth("sign in"))),
            serde_json::json!({ "request": "9", "error": "sign in", "code": "auth" })
        );
    }
}
