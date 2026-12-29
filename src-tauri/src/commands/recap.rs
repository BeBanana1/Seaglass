//! Monthly and yearly recap (gitea#417): rankings, listening time, discoveries and
//! habits of a calendar month or year, in local time. Everything comes from the history
//! of this device (`store::recap`, `store::stats`); only the tracks of old plays
//! and the artists' pictures are requested from TIDAL, as for the statistics.
//! Timeline, heatmap and highlights since gitea#521 (`store::moments`).

use std::ops::RangeInclusive;
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use super::play_stats::{Counted, blocking, complete, pictured, start_backfill};
use super::{AppState, CmdResult};
use crate::i18n::tr;
use crate::store::{AudioTotals, CivilPeriod, Habits, Moments, Store};
use crate::tidal::TidalClient;
use crate::tidal::models::{AlbumSummary, ArtistSummary, Track, TrackId};

const LIMIT: usize = 10;

/// Period that has plays. `month` absent: the whole year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct RecapPeriod {
    pub year: i32,
    pub month: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct Recap {
    #[cfg_attr(test, ts(type = "number"))]
    pub plays: i64,
    /// Approximate listening time, in seconds (see `PlayStats`).
    #[cfg_attr(test, ts(type = "number"))]
    pub seconds: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub unknown: i64,
    /// Days with at least one play.
    #[cfg_attr(test, ts(type = "number"))]
    pub days: i64,
    pub tracks: Vec<Counted<Track>>,
    pub albums: Vec<Counted<AlbumSummary>>,
    pub artists: Vec<Counted<ArtistSummary>>,
    /// Artists with no play before the period, most played first.
    pub new_artists: Vec<Counted<ArtistSummary>>,
    #[cfg_attr(test, ts(type = "number"))]
    pub new_artist_count: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub new_track_count: i64,
    /// Plays per weekday, Monday first.
    #[cfg_attr(test, ts(type = "Array<number>"))]
    pub weekdays: Vec<i64>,
    /// Plays per local hour, from 0 to 23.
    #[cfg_attr(test, ts(type = "Array<number>"))]
    pub hours: Vec<i64>,
    /// Most played day (0 = Monday), absent without plays.
    pub top_weekday: Option<usize>,
    pub top_hour: Option<usize>,
    /// Plays per month for a year, per day for a month.
    #[cfg_attr(test, ts(type = "Array<number>"))]
    pub timeline: Vec<i64>,
    /// Plays by weekday (Monday first) then local hour.
    #[cfg_attr(test, ts(type = "Array<Array<number>>"))]
    pub grid: Vec<Vec<i64>>,
    /// Longest run of consecutive listening days.
    #[cfg_attr(test, ts(type = "number"))]
    pub streak: i64,
    /// Track played the most times in a single day (at least twice).
    pub top_day: Option<TopDay>,
    pub first_track: Option<Track>,
    /// Audio side (gitea#524), over the listens recorded with their format; absent when none of
    /// the period has one.
    pub audio: Option<AudioRecap>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct AudioRecap {
    /// Listens with a known format: the shares below are out of this number.
    #[cfg_attr(test, ts(type = "number"))]
    pub known: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub hires: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub lossless: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub lossy: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub bit_perfect: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub bit_perfect_seconds: i64,
    pub formats: Vec<PlayedFormat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct PlayedFormat {
    pub codec: String,
    pub bit_depth: Option<u8>,
    pub sample_rate: Option<u32>,
    #[cfg_attr(test, ts(type = "number"))]
    pub plays: i64,
}

impl AudioRecap {
    fn from_totals(totals: AudioTotals) -> Option<Self> {
        (totals.known > 0).then(|| Self {
            known: totals.known,
            hires: totals.hires,
            lossless: totals.lossless,
            lossy: totals.lossy,
            bit_perfect: totals.bit_perfect,
            bit_perfect_seconds: totals.bit_perfect_seconds,
            formats: totals
                .formats
                .into_iter()
                .map(|f| PlayedFormat {
                    codec: f.codec,
                    bit_depth: f.bit_depth,
                    sample_rate: f.sample_rate,
                    plays: f.plays,
                })
                .collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/", rename = "RecapTopDay")
)]
pub struct TopDay {
    pub track: Track,
    #[cfg_attr(test, ts(type = "number"))]
    pub plays: i64,
    /// Local day, `YYYY-MM-DD`.
    pub date: String,
}

/// Years a recap can be asked for. Not 9999: a period ends where the next one starts, and SQLite has
/// no dates past that year (#456).
const YEARS: RangeInclusive<i32> = 1970..=9998;

/// Months that have plays, grouped under their year: the year first, then its months, from
/// most recent to oldest.
#[tauri::command]
pub async fn recap_periods(state: State<'_, AppState>) -> CmdResult<Vec<RecapPeriod>> {
    let Some(store) = state.store.clone() else {
        return Ok(Vec::new());
    };
    let months = blocking(&store, |s| s.recap_months()).await?;
    Ok(with_years(&months))
}

#[tauri::command]
pub async fn recap(state: State<'_, AppState>, year: i32, month: Option<u32>) -> CmdResult<Recap> {
    if !YEARS.contains(&year) || month.is_some_and(|m| !(1..=12).contains(&m)) {
        return Err(tr("période invalide", "invalid period").into());
    }
    let Some(store) = state.store.clone() else {
        return Ok(Recap::default());
    };
    let period = CivilPeriod { year, month };
    let span = blocking(&store, move |s| s.civil_span(period)).await?;
    let top = blocking(&store, move |s| s.top_tracks(span, 1, LIMIT)).await?;
    let tracks = complete(&state.tidal, &store, top).await;
    let (top_artists, new_artists) = blocking(&store, move |s| {
        Ok((s.top_artists(span, LIMIT)?, s.new_artists(span, LIMIT)?))
    })
    .await?;
    let artists = pictured(&state.tidal, &store, top_artists).await;
    let (timeline, moments) =
        blocking(&store, move |s| Ok((s.timeline(period)?, s.moments(span)?))).await?;
    let (top_day, first_track) = highlights(&state.tidal, &store, moments.clone()).await;
    let new_artists = pictured(&state.tidal, &store, new_artists).await;
    let recap = blocking(&store, move |s| {
        let totals = s.play_totals(span)?;
        let (new_artist_count, new_track_count) = s.discovery_counts(span)?;
        let habits = s.habits(span)?;
        let albums = s.top_albums(span, 1, LIMIT)?;
        let audio = AudioRecap::from_totals(s.audio_totals(span)?);
        Ok(Recap {
            plays: totals.plays,
            seconds: totals.seconds,
            unknown: totals.unknown,
            days: habits.days,
            tracks,
            albums: albums
                .into_iter()
                .map(|(item, plays)| Counted { item, plays })
                .collect(),
            artists,
            new_artists,
            new_artist_count,
            new_track_count,
            timeline,
            streak: moments.streak,
            top_day,
            first_track,
            audio,
            ..from_habits(&habits)
        })
    })
    .await?;
    if recap.unknown > 0 {
        start_backfill(&state.tidal, &store);
    }
    Ok(recap)
}

/// Completes the tracks of the highlights from TIDAL when the history lacks them (old
/// plays), like the rankings. A track TIDAL no longer has is left out.
async fn highlights(
    tidal: &Arc<TidalClient>,
    store: &Arc<Store>,
    moments: Moments,
) -> (Option<TopDay>, Option<Track>) {
    let mut wanted = Vec::new();
    if let Some(day) = &moments.top_day {
        wanted.push(day.track.clone());
    }
    if let Some(first) = &moments.first {
        wanted.push(first.clone());
    }
    let found = complete(tidal, store, wanted).await;
    let pick = |id: TrackId| {
        found
            .iter()
            .find(|c| c.item.id == id)
            .map(|c| c.item.clone())
    };
    let top_day = moments.top_day.and_then(|day| {
        Some(TopDay {
            track: pick(day.track.0)?,
            plays: day.track.2,
            date: day.date,
        })
    });
    let first_track = moments.first.and_then(|first| pick(first.0));
    (top_day, first_track)
}

/// Adds each year in front of its months (already sorted from most recent to oldest).
fn with_years(months: &[CivilPeriod]) -> Vec<RecapPeriod> {
    let mut out: Vec<RecapPeriod> = Vec::new();
    for m in months {
        if out.last().is_none_or(|p| p.year != m.year) {
            out.push(RecapPeriod {
                year: m.year,
                month: None,
            });
        }
        out.push(RecapPeriod {
            year: m.year,
            month: m.month,
        });
    }
    out
}

/// Breakdowns and maxima; the week starts on Monday. On a tie, the first one wins.
fn from_habits(habits: &Habits) -> Recap {
    let weekdays: Vec<i64> = (1..=7).map(|d| habits.weekdays[d % 7]).collect();
    let hours = habits.hours.to_vec();
    let grid = (1..=7).map(|d| habits.grid[d % 7].to_vec()).collect();
    Recap {
        grid,
        top_weekday: busiest(&weekdays),
        top_hour: busiest(&hours),
        weekdays,
        hours,
        ..Recap::default()
    }
}

fn busiest(counts: &[i64]) -> Option<usize> {
    let max = *counts.iter().max()?;
    if max == 0 {
        return None;
    }
    counts.iter().position(|&n| n == max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_come_before_their_months() {
        let months = [(2026, 3), (2026, 1), (2025, 12)].map(|(year, m)| CivilPeriod {
            year,
            month: Some(m),
        });
        let out: Vec<_> = with_years(&months)
            .into_iter()
            .map(|p| (p.year, p.month))
            .collect();
        assert_eq!(
            out,
            [
                (2026, None),
                (2026, Some(3)),
                (2026, Some(1)),
                (2025, None),
                (2025, Some(12))
            ]
        );
    }

    #[test]
    fn habits_start_on_monday() {
        let mut habits = Habits::default();
        habits.weekdays[0] = 5; // Sunday
        habits.weekdays[1] = 2; // Monday
        habits.hours[22] = 4;
        habits.hours[8] = 4;
        habits.grid[0][22] = 5;
        let recap = from_habits(&habits);
        assert_eq!(recap.weekdays, [2, 0, 0, 0, 0, 0, 5]);
        assert_eq!(recap.grid.len(), 7);
        assert_eq!(recap.grid[6][22], 5);
        assert_eq!(recap.top_weekday, Some(6));
        // Tie: the first hour wins.
        assert_eq!(recap.top_hour, Some(8));
        assert_eq!(from_habits(&Habits::default()).top_hour, None);
    }
}
