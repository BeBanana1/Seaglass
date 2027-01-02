//! Android Auto's glue (#204, #549): reads pins, mixes, recent plays, albums, playlists,
//! artists, and search results with the app's commands, plays a chosen id or voice query, and
//! answers the car through `Bridge`. Compiled on Android only.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Instant;

use super::tree::{
    CachedList, CarError, ErrorCode, Item, MIXES, Node, RECENT, Target, VoicePick,
    album_track_items, artist_items, cache_get, cache_put, mix_items, mix_track_items, pin_items,
    play_args, play_args_ids, play_result_args, playlist_track_items, recent_items, result_args,
    root_items, search_items, search_result_args, source, track_items, voice_candidates,
};
use crate::commands::settings::pins::Pin;
use crate::content::filtered;
use crate::i18n::tr;
use crate::player::PlaySource;
use crate::tidal::models::{MediaItem, MixSummary, Track};

const RECENT_ALBUMS_LIMIT: usize = 20;
const RECENT_TRACKS_LIMIT: usize = 30;

static LIST_CACHE: Mutex<Vec<CachedList>> = Mutex::new(Vec::new());

fn remember_list(key: &str, tracks: &[Track], source: Option<PlaySource>) {
    let ids: Vec<u64> = tracks.iter().map(|t| t.id.0).collect();
    if let Ok(mut entries) = LIST_CACHE.lock() {
        cache_put(&mut entries, key.to_owned(), ids, source, Instant::now());
    }
}

fn cached_list(key: &str) -> Option<(Vec<u64>, Option<PlaySource>)> {
    LIST_CACHE
        .lock()
        .ok()
        .and_then(|mut entries| cache_get(&mut entries, key, Instant::now()))
}

fn clear_cache(parent: &str) {
    if let Ok(mut entries) = LIST_CACHE.lock() {
        match parent {
            super::tree::ROOT => entries.clear(),
            super::tree::PINS => entries.retain(|e| !e.key_starts_with("pin/")),
            MIXES => entries.retain(|e| !e.key_starts_with("mix/")),
            RECENT => entries.retain(|e| !e.key_is(RECENT)),
            _ => entries.clear(),
        }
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

async fn load_mixes(app: &tauri::AppHandle) -> Result<Vec<MixSummary>, CarError> {
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let (favs, home) = tokio::join!(state.tidal.favorite_mixes(), state.tidal.home_start());
    if favs.is_err() && home.is_err() {
        let err = favs.err().or_else(|| home.err());
        return Err(CarError::io(
            err.map(crate::commands::err).unwrap_or_default(),
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Ok(list) = favs {
        for mix in list {
            if seen.insert(mix.id.clone()) {
                out.push(mix);
            }
        }
    }
    if let Ok(page) = home {
        for row in filtered(page.rows) {
            for item in row.items {
                if let MediaItem::Mix(mix) = item
                    && seen.insert(mix.id.clone())
                {
                    out.push(mix);
                }
            }
        }
    }
    Ok(out)
}

async fn load_recent_tracks(app: &tauri::AppHandle) -> Result<Vec<Track>, CarError> {
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let Some(store) = state.store.clone() else {
        return Ok(Vec::new());
    };
    tokio::task::spawn_blocking(move || store.recent_tracks(RECENT_TRACKS_LIMIT))
        .await
        .map_err(|e| CarError::unknown(e.to_string()))?
        .map_err(|e| CarError::unknown(e.to_string()))
}

async fn load_recent(
    app: &tauri::AppHandle,
) -> Result<(Vec<crate::tidal::models::AlbumSummary>, Vec<Track>), CarError> {
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let Some(store) = state.store.clone() else {
        return Ok((Vec::new(), Vec::new()));
    };
    tokio::task::spawn_blocking(move || {
        Ok::<_, crate::store::StoreError>((
            store.recent_albums(RECENT_ALBUMS_LIMIT)?,
            store.recent_tracks(RECENT_TRACKS_LIMIT)?,
        ))
    })
    .await
    .map_err(|e| CarError::unknown(e.to_string()))?
    .map_err(|e| CarError::unknown(e.to_string()))
}

/// Children of `parent`, sent back to the car.
async fn children(app: &tauri::AppHandle, parent: &str) -> Result<Vec<Item>, CarError> {
    use crate::commands::catalog;
    use tauri::Manager;

    ensure_signed_in(app).await?;
    let state = || {
        app.try_state::<crate::AppState>()
            .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))
    };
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
        Some(Node::Mixes) => {
            let mixes = load_mixes(app).await?;
            if mixes.is_empty() {
                return Err(CarError::unknown(tr(
                    "Aucun mix disponible",
                    "No mixes available",
                )));
            }
            Ok(mix_items(&mixes))
        }
        Some(Node::Recent) => {
            let (albums, tracks) = load_recent(app).await?;
            if albums.is_empty() && tracks.is_empty() {
                return Err(CarError::unknown(tr(
                    "Aucune écoute récente",
                    "No recent plays",
                )));
            }
            remember_list(RECENT, &tracks, None);
            Ok(recent_items(&albums, &tracks))
        }
        Some(Node::Pin(key)) => {
            let pin = find(pins(app).await?, &key)?;
            let tracks = tracks_of(app, &pin).await?;
            remember_list(&format!("pin/{key}"), &tracks, Some(source(&pin)));
            Ok(track_items(&key, &tracks))
        }
        Some(Node::Mix(id)) => {
            let page = catalog::mix(state()?, id.clone())
                .await
                .map_err(CarError::io)?;
            remember_list(
                &format!("mix/{id}"),
                &page.tracks,
                Some(PlaySource::Mix {
                    id: id.clone(),
                    title: page.mix.title,
                }),
            );
            Ok(mix_track_items(&id, &page.tracks))
        }
        Some(Node::Album(id)) => {
            let page = catalog::album(state()?, id).await.map_err(CarError::io)?;
            remember_list(
                &format!("album/{id}"),
                &page.tracks,
                Some(PlaySource::Album {
                    id,
                    title: page.album.title,
                }),
            );
            Ok(album_track_items(id, &page.tracks))
        }
        Some(Node::Playlist(uuid)) => {
            let page = catalog::playlist(state()?, uuid.clone(), None)
                .await
                .map_err(CarError::io)?;
            let (tracks, title) = match page {
                Some(page) => (
                    page.tracks.into_iter().map(|e| e.track).collect::<Vec<_>>(),
                    page.playlist.title,
                ),
                None => (Vec::new(), String::new()),
            };
            remember_list(
                &format!("playlist/{uuid}"),
                &tracks,
                Some(PlaySource::Playlist {
                    uuid: uuid.clone(),
                    title,
                }),
            );
            Ok(playlist_track_items(&uuid, &tracks))
        }
        Some(Node::Artist(id)) => {
            let page = catalog::artist(state()?, id).await.map_err(CarError::io)?;
            remember_list(
                &format!("artist/{id}"),
                &page.top_tracks,
                Some(PlaySource::Artist {
                    id,
                    name: page.artist.name.clone(),
                }),
            );
            Ok(artist_items(id, &page))
        }
        None => Err(CarError::bad_value(tr(
            "Élément introuvable",
            "Item not found",
        ))),
    }
}

async fn resolve_target(
    app: &tauri::AppHandle,
    target: &Target,
) -> Result<(Vec<u64>, usize, Option<bool>, Option<PlaySource>), CarError> {
    use crate::commands::catalog;
    use tauri::Manager;

    let state = || {
        app.try_state::<crate::AppState>()
            .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))
    };
    let not_found = || CarError::bad_value(tr("Titre introuvable", "Track not found"));
    let cache_key = target.cache_key();

    match target {
        Target::Shuffle(key) | Target::Track(key, _) => {
            let pin = find(pins(app).await?, key)?;
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            let tracks = tracks_of(app, &pin).await?;
            let src = Some(source(&pin));
            remember_list(&cache_key, &tracks, src.clone());
            let (ids, start, shuffle) = play_args(target, &tracks).ok_or_else(not_found)?;
            Ok((ids, start, shuffle, src))
        }
        Target::ShuffleMix(id) | Target::MixTrack(id, _) => {
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            let page = catalog::mix(state()?, id.clone())
                .await
                .map_err(CarError::io)?;
            let src = Some(PlaySource::Mix {
                id: id.clone(),
                title: page.mix.title,
            });
            remember_list(&cache_key, &page.tracks, src.clone());
            let (ids, start, shuffle) = play_args(target, &page.tracks).ok_or_else(not_found)?;
            Ok((ids, start, shuffle, src))
        }
        Target::ShuffleAlbum(id) | Target::AlbumTrack(id, _) => {
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            let page = catalog::album(state()?, *id).await.map_err(CarError::io)?;
            let src = Some(PlaySource::Album {
                id: *id,
                title: page.album.title,
            });
            remember_list(&cache_key, &page.tracks, src.clone());
            let (ids, start, shuffle) = play_args(target, &page.tracks).ok_or_else(not_found)?;
            Ok((ids, start, shuffle, src))
        }
        Target::ShufflePlaylist(uuid) | Target::PlaylistTrack(uuid, _) => {
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            let page = catalog::playlist(state()?, uuid.clone(), None)
                .await
                .map_err(CarError::io)?;
            let (tracks, title) = match page {
                Some(page) => (
                    page.tracks.into_iter().map(|e| e.track).collect::<Vec<_>>(),
                    page.playlist.title,
                ),
                None => (Vec::new(), String::new()),
            };
            let src = Some(PlaySource::Playlist {
                uuid: uuid.clone(),
                title,
            });
            remember_list(&cache_key, &tracks, src.clone());
            let (ids, start, shuffle) = play_args(target, &tracks).ok_or_else(not_found)?;
            Ok((ids, start, shuffle, src))
        }
        Target::ShuffleArtist(id) | Target::ArtistTrack(id, _) => {
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            let page = catalog::artist(state()?, *id).await.map_err(CarError::io)?;
            let src = Some(PlaySource::Artist {
                id: *id,
                name: page.artist.name,
            });
            remember_list(&cache_key, &page.top_tracks, src.clone());
            let (ids, start, shuffle) =
                play_args(target, &page.top_tracks).ok_or_else(not_found)?;
            Ok((ids, start, shuffle, src))
        }
        Target::RecentTrack(_) => {
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            let tracks = load_recent_tracks(app).await?;
            remember_list(&cache_key, &tracks, None);
            let (ids, start, shuffle) = play_args(target, &tracks).ok_or_else(not_found)?;
            Ok((ids, start, shuffle, None))
        }
        Target::SearchTrack(tid) => {
            if let Some((ids, src)) = cached_list(&cache_key)
                && let Some((ids, start, shuffle)) = play_args_ids(target, &ids)
            {
                return Ok((ids, start, shuffle, src));
            }
            Ok((vec![*tid], 0, None, None))
        }
    }
}

async fn play_resolved(
    app: &tauri::AppHandle,
    ids: Vec<u64>,
    start: usize,
    shuffle: Option<bool>,
    src: Option<PlaySource>,
) -> Result<(), CarError> {
    use tauri::Manager;

    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let remote = app
        .try_state::<crate::handoff::remote::RemoteControlState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    crate::commands::player::play_tracks(app.clone(), state, remote, ids, start, shuffle, src)
        .await
        .map_err(CarError::unknown)
}

/// Plays a media id chosen in the car: the container's whole list, like its page's Play button.
async fn play_id(app: &tauri::AppHandle, id: &str) -> Result<(), CarError> {
    ensure_signed_in(app).await?;
    let target = Target::parse(id)
        .ok_or_else(|| CarError::bad_value(tr("Élément introuvable", "Item not found")))?;
    let (ids, start, shuffle, src) = resolve_target(app, &target).await?;
    play_resolved(app, ids, start, shuffle, src).await
}

async fn run_search(app: &tauri::AppHandle, query: String) -> Result<Vec<Item>, CarError> {
    use tauri::Manager;

    ensure_signed_in(app).await?;
    let trimmed = query.trim().to_owned();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    let results = crate::commands::catalog::search(state, trimmed.clone())
        .await
        .map_err(CarError::io)?;
    remember_list(
        "search",
        &results.tracks,
        Some(PlaySource::Search { query: trimmed }),
    );
    Ok(search_items(&results))
}

async fn play_query(app: &tauri::AppHandle, query: String) -> Result<(), CarError> {
    use crate::commands::catalog;
    use crate::player::Cmd;
    use tauri::Manager;

    ensure_signed_in(app).await?;
    let trimmed = query.trim().to_owned();
    let state = app
        .try_state::<crate::AppState>()
        .ok_or_else(|| CarError::unknown(tr("Seaglass démarre…", "Seaglass is starting…")))?;
    if trimmed.is_empty() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if state.player.send(Cmd::GetState(tx)).await.is_ok()
            && let Ok(player_state) = rx.await
            && player_state.track.is_some()
        {
            let _ = state.player.send(Cmd::SetPaused(false)).await;
            return Ok(());
        }
        let recent = load_recent_tracks(app).await?;
        if !recent.is_empty() {
            let ids = recent.into_iter().map(|t| t.id.0).collect();
            return play_resolved(app, ids, 0, Some(true), None).await;
        }
        return Err(CarError::unknown(tr("Rien à lire", "Nothing to play")));
    }
    let results = catalog::search(state.clone(), trimmed.clone())
        .await
        .map_err(CarError::io)?;
    for candidate in voice_candidates(&trimmed, &results) {
        match candidate {
            VoicePick::Tracks { ids, start } => {
                return play_resolved(
                    app,
                    ids,
                    start,
                    None,
                    Some(PlaySource::Search { query: trimmed }),
                )
                .await;
            }
            VoicePick::Album { id, title } => {
                if let Ok(page) = catalog::album(state.clone(), id).await
                    && !page.tracks.is_empty()
                {
                    let ids = page.tracks.into_iter().map(|t| t.id.0).collect();
                    return play_resolved(app, ids, 0, None, Some(PlaySource::Album { id, title }))
                        .await;
                }
            }
            VoicePick::Artist { id, name } => {
                if let Ok(page) = catalog::artist(state.clone(), id).await
                    && !page.top_tracks.is_empty()
                {
                    let ids = page.top_tracks.into_iter().map(|t| t.id.0).collect();
                    return play_resolved(app, ids, 0, None, Some(PlaySource::Artist { id, name }))
                        .await;
                }
            }
        }
    }
    Err(CarError::bad_value(tr("Aucun résultat", "No results")))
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

/// `carSearch` action of the session: answers through `Bridge.carSearchResult`.
pub fn search(app: &tauri::AppHandle, request: String, query: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = run_search(&app, query).await;
        if let Err(e) = &result {
            tracing::warn!("car search failed: {}", e.message);
        }
        if let Err(e) = tauri_plugin_seaglass_mobile::direct::call::<serde::de::IgnoredAny>(
            "carSearchResult",
            search_result_args(&request, result),
        )
        .await
        {
            tracing::warn!("car search result not sent: {e}");
        }
    });
}

/// `carPlaySearch` action of the session: answers through `Bridge.carPlayResult`.
pub fn play_search(app: &tauri::AppHandle, request: String, query: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = play_query(&app, query).await;
        if let Err(e) = &result {
            tracing::warn!("car search query not played: {}", e.message);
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

/// Clears the short-lived list cache and tells Android Auto to reload `parent`.
pub fn notify_changed(parent: &'static str) {
    clear_cache(parent);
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
