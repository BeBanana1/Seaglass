//! Custom smart playlists built from rules (#153): Tauri commands and track completion.
//! Pure filtering and sorting live in `eval`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tauri::State;

use super::play_history::now_ms;
use super::play_stats::{blocking, fetch};
use super::smart_lists::{finish, unavailable};
use super::{AppState, CmdResult, err};
use crate::content::ContentFilter;
use crate::i18n::tr;
use crate::store::{
    CustomSmartList, CustomSmartListInput, SmartPreset, SmartRuleError, Span, Store,
};
use crate::tidal::TidalClient;
use crate::tidal::models::{LikedIds, Track, TrackId};

mod eval;

use eval::{
    EvalContext, LikedNeed, collect_periods, evaluate_candidates, liked_need, matches_metadata,
    needs_followed_artists, resolve_period,
};

fn no_store() -> String {
    tr(
        "base de données locale indisponible",
        "local database unavailable",
    )
    .to_owned()
}

/// Evaluates a custom smart playlist against local history, favorites, and catalog filters.
pub(crate) async fn custom_smart_tracks(
    tidal: &Arc<TidalClient>,
    store: &Arc<Store>,
    list: &CustomSmartList,
) -> CmdResult<Vec<Track>> {
    let now = now_ms();
    let period_keys = collect_periods(&list.rules);
    let need = liked_need(list);
    let ids_needed = need == LikedNeed::Ids || needs_followed_artists(&list.rules);
    let (liked, ids) = tokio::try_join!(
        async {
            match need {
                LikedNeed::Tracks => Ok(tidal.favorite_tracks().await?.items),
                LikedNeed::Ids | LikedNeed::Nothing => Ok(Vec::new()),
            }
        },
        async {
            if ids_needed {
                tidal.liked_ids().await
            } else {
                Ok(LikedIds::default())
            }
        },
    )
    .map_err(err)?;
    let followed: HashSet<u64> = ids.artists.into_iter().collect();
    // Read for the followed artists alone, they are left aside: they also have the unavailable tracks,
    // which the list of liked tracks does not, and "liked" would depend on another rule (#456).
    let liked_ids: HashSet<TrackId> = match need {
        LikedNeed::Ids => ids.tracks.into_iter().collect(),
        LikedNeed::Tracks | LikedNeed::Nothing => HashSet::new(),
    };

    let (periods, history) = blocking(store, move |s| {
        let mut periods = Vec::with_capacity(period_keys.len());
        for p in period_keys {
            periods.push((p, resolve_period(s, p, now)?));
        }
        let spans: Vec<Span> = periods.iter().map(|(_, span)| *span).collect();
        let history = s.play_history_summary(&spans)?;
        Ok((periods, history))
    })
    .await?;

    let content = ContentFilter::current();
    let ctx = EvalContext {
        followed: &followed,
        liked_ids: &liked_ids,
        periods: &periods,
        now,
        content: &content,
    };
    let candidates = {
        let mut rng = rand::rng();
        evaluate_candidates(list, history, liked, &ctx, &mut rng)
    };

    let ids: Vec<TrackId> = candidates.iter().map(|(id, _)| *id).collect();
    let unavailable = unavailable(tidal, &ids).await?;
    let missing: Vec<TrackId> = candidates
        .iter()
        .filter(|(id, track)| track.is_none() && !unavailable.contains(id))
        .map(|(id, _)| *id)
        .collect();
    let fetched = fetch(tidal, &missing).await;
    if !fetched.is_empty() {
        let save = fetched.clone();
        if let Err(e) = blocking(store, move |s| s.save_played_tracks(&save)).await {
            tracing::warn!("history tracks not completed: {e}");
        }
    }

    let fetched_map: HashMap<TrackId, Track> = fetched.into_iter().map(|t| (t.id, t)).collect();
    let tracks: Vec<Track> = candidates
        .into_iter()
        .filter(|(id, _)| !unavailable.contains(id))
        .filter_map(|(id, track)| match track {
            Some(t) => Some(t),
            None => fetched_map
                .get(&id)
                .filter(|t| matches_metadata(&list.rules, t, &followed))
                .cloned(),
        })
        .collect();

    Ok(finish(tidal, tracks, list.limit as usize).await)
}

#[tauri::command]
pub async fn custom_smart_lists(state: State<'_, AppState>) -> CmdResult<Vec<CustomSmartList>> {
    let Some(store) = state.store.clone() else {
        return Ok(Vec::new());
    };
    blocking(&store, |s| s.custom_smart_lists()).await
}

#[tauri::command]
pub async fn custom_smart_list(
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<Option<CustomSmartList>> {
    let Some(store) = state.store.clone() else {
        return Ok(None);
    };
    blocking(&store, move |s| s.custom_smart_list(&id)).await
}

#[tauri::command]
pub async fn create_custom_smart_list(
    state: State<'_, AppState>,
    input: CustomSmartListInput,
) -> CmdResult<CustomSmartList> {
    let Some(store) = state.store.clone() else {
        return Err(no_store());
    };
    let now = now_ms();
    tokio::task::spawn_blocking(move || store.create_custom_smart_list(input, now))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
pub async fn update_custom_smart_list(
    state: State<'_, AppState>,
    id: String,
    input: CustomSmartListInput,
) -> CmdResult<CustomSmartList> {
    let Some(store) = state.store.clone() else {
        return Err(no_store());
    };
    let now = now_ms();
    tokio::task::spawn_blocking(move || store.update_custom_smart_list(&id, input, now))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
pub async fn delete_custom_smart_list(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let Some(store) = state.store.clone() else {
        return Ok(());
    };
    blocking(&store, move |s| s.delete_custom_smart_list(&id)).await?;
    Ok(())
}

#[tauri::command]
pub async fn custom_smart_list_tracks(
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<Vec<Track>> {
    let Some(store) = state.store.clone() else {
        return Ok(Vec::new());
    };
    let list = blocking(&store, move |s| s.custom_smart_list(&id))
        .await?
        .ok_or_else(|| err(SmartRuleError::NotFound))?;
    custom_smart_tracks(&state.tidal, &store, &list).await
}

#[tauri::command]
pub async fn smart_list_presets() -> CmdResult<Vec<SmartPreset>> {
    Ok(crate::store::smart_list_presets())
}
