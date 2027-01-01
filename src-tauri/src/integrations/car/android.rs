//! Android Auto's glue (#204): reads the pins and their tracks with the app's commands, plays a
//! chosen id, and answers the car through `Bridge`. Compiled on Android only.

use std::sync::Mutex;
use std::time::Instant;

use super::tree::{
    CachedPin, CarError, ErrorCode, Item, Node, Target, cache_get, cache_put, pin_items, play_args,
    play_args_ids, play_result_args, result_args, root_items, source, track_items,
};
use crate::commands::settings::pins::Pin;
use crate::i18n::tr;
use crate::tidal::models::Track;

static PIN_CACHE: Mutex<Vec<CachedPin>> = Mutex::new(Vec::new());

fn remember_pin(key: &str, tracks: &[Track]) {
    let ids: Vec<u64> = tracks.iter().map(|t| t.id.0).collect();
    if let Ok(mut entries) = PIN_CACHE.lock() {
        cache_put(&mut entries, key.to_owned(), ids, Instant::now());
    }
}

fn cached_pin(key: &str) -> Option<Vec<u64>> {
    PIN_CACHE
        .lock()
        .ok()
        .and_then(|mut entries| cache_get(&mut entries, key, Instant::now()))
}

fn clear_cache() {
    if let Ok(mut entries) = PIN_CACHE.lock() {
        entries.clear();
    }
}

/// Ensures the backend state is ready and a TIDAL session is active (restoring the stored
/// refresh token if the WebView has not checked auth yet).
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
        Pin::Album { id, .. } => {
            catalog::album(state, *id)
                .await
                .map_err(CarError::io)?
                .tracks
        }
        Pin::Mix { id, .. } => {
            catalog::mix(state, id.clone())
                .await
                .map_err(CarError::io)?
                .tracks
        }
        Pin::LikedTracks => entries(
            catalog::library_tracks(app.clone(), state, None)
                .await
                .map_err(CarError::io)?
                .map(|list| list.items)
                .unwrap_or_default(),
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

async fn pins(app: &tauri::AppHandle) -> Result<Vec<Pin>, CarError> {
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    Ok(crate::commands::settings::read(&state).await.pins)
}

fn find(pins: Vec<Pin>, key: &str) -> Result<Pin, CarError> {
    pins.into_iter()
        .find(|pin| pin.key() == key)
        .ok_or_else(|| CarError::bad_value(tr("Épingle introuvable", "Pin not found")))
}

/// Children of `parent`, sent back to the car.
async fn children(app: &tauri::AppHandle, parent: &str) -> Result<Vec<Item>, CarError> {
    ensure_signed_in(app).await?;
    match Node::parse(parent) {
        Some(Node::Root) => Ok(root_items()),
        Some(Node::Pins) => {
            let list = pins(app).await?;
            if list.is_empty() {
                return Err(CarError::unknown(tr(
                    "Épinglez des playlists dans Seaglass",
                    "Pin playlists in Seaglass",
                )));
            }
            Ok(pin_items(&list))
        }
        Some(Node::Pin(key)) => {
            let pin = find(pins(app).await?, &key)?;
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
async fn play_id(app: &tauri::AppHandle, id: &str) -> Result<(), CarError> {
    use tauri::Manager;

    ensure_signed_in(app).await?;
    let target = Target::parse(id)
        .ok_or_else(|| CarError::bad_value(tr("Élément introuvable", "Item not found")))?;
    let pin = find(pins(app).await?, target.key())?;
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
