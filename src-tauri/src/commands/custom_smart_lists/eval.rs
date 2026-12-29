//! Pure rule evaluation, period resolution, and candidate sorting for custom smart playlists (#153).

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use rand::Rng;
use rand::seq::SliceRandom;

use super::super::smart_lists::DAY_MS;
use crate::content::ContentFilter;
use crate::store::{
    CivilPeriod, CustomSmartList, PlayCountOp, SmartPeriod, SmartRule, SmartSort, Span, Store,
    StoreError, TrackPlaySummary,
};
use crate::tidal::models::{Track, TrackEntry, TrackId};

#[derive(Debug, Clone)]
struct Candidate {
    track_id: TrackId,
    track: Option<Track>,
    total_plays: i64,
    last_played: Option<i64>,
    period_plays: Vec<i64>,
    liked: bool,
    added_at: Option<i64>,
}

pub(super) struct EvalContext<'a> {
    pub followed: &'a HashSet<u64>,
    /// Liked tracks known by their id only (`LikedNeed::Ids`).
    pub liked_ids: &'a HashSet<TrackId>,
    pub periods: &'a [(SmartPeriod, Span)],
    pub now: i64,
    pub content: &'a ContentFilter,
}

/// Resolves a `SmartPeriod` to a `[since, until[` millisecond interval.
pub(super) fn resolve_period(
    store: &Store,
    period: SmartPeriod,
    now: i64,
) -> Result<Span, StoreError> {
    match period {
        SmartPeriod::LastDays { days } => Ok(Span::since(
            now.saturating_sub(i64::from(days).saturating_mul(DAY_MS)),
        )),
        SmartPeriod::LastMonths { months } => Ok(Span::since(
            now.saturating_sub(i64::from(months).saturating_mul(30).saturating_mul(DAY_MS)),
        )),
        SmartPeriod::Year { year } => store.civil_span(CivilPeriod { year, month: None }),
    }
}

pub(super) fn collect_periods(rules: &[SmartRule]) -> Vec<SmartPeriod> {
    let mut out = Vec::new();
    for rule in rules {
        let period = match rule {
            SmartRule::PlayCount { period, .. } | SmartRule::Liked { period } => *period,
            _ => None,
        };
        if let Some(p) = period
            && !out.contains(&p)
        {
            out.push(p);
        }
    }
    out
}

/// What a list asks of the liked tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LikedNeed {
    Nothing,
    /// Which tracks are liked: they only filter the history, and one request gives them all (#456).
    Ids,
    /// The tracks themselves, with the date they were liked: up to 100 pages.
    Tracks,
}

pub(super) fn liked_need(list: &CustomSmartList) -> LikedNeed {
    let mut only_played = false;
    let mut liked = false;
    let mut dated = list.sort == SmartSort::RecentlyLiked;
    for rule in &list.rules {
        match rule {
            SmartRule::PlayCount {
                op: PlayCountOp::AtLeast,
                count,
                ..
            } if *count >= 1 => only_played = true,
            SmartRule::Liked { period } => {
                liked = true;
                dated |= period.is_some();
            }
            _ => {}
        }
    }
    // Unless it only keeps played tracks, a liked one that never was may be in the list.
    if dated || !only_played {
        LikedNeed::Tracks
    } else if liked {
        LikedNeed::Ids
    } else {
        LikedNeed::Nothing
    }
}

pub(super) fn needs_followed_artists(rules: &[SmartRule]) -> bool {
    rules.iter().any(|r| matches!(r, SmartRule::FollowedArtist))
}

pub(super) fn matches_metadata(
    rules: &[SmartRule],
    track: &Track,
    followed: &HashSet<u64>,
) -> bool {
    rules.iter().all(|rule| match rule {
        SmartRule::FollowedArtist => track.artists.iter().any(|a| followed.contains(&a.id)),
        SmartRule::HiResOnly => track.hires,
        SmartRule::Explicit { explicit } => track.explicit == *explicit,
        SmartRule::PlayCount { .. } | SmartRule::NotPlayedFor { .. } | SmartRule::Liked { .. } => {
            true
        }
    })
}

fn matches_candidate(
    c: &Candidate,
    rules: &[SmartRule],
    period_index: &HashMap<SmartPeriod, usize>,
    ctx: &EvalContext<'_>,
) -> bool {
    let activity_ok = rules.iter().all(|rule| match rule {
        SmartRule::PlayCount { op, count, period } => {
            let plays = match period {
                Some(p) => period_index
                    .get(p)
                    .map_or(0, |&idx| c.period_plays.get(idx).copied().unwrap_or(0)),
                None => c.total_plays,
            };
            match op {
                PlayCountOp::AtLeast => plays >= i64::from(*count),
                PlayCountOp::AtMost => plays <= i64::from(*count),
            }
        }
        SmartRule::NotPlayedFor { months } => {
            let cutoff = ctx
                .now
                .saturating_sub(i64::from(*months).saturating_mul(30).saturating_mul(DAY_MS));
            c.last_played.is_none_or(|at| at < cutoff)
        }
        SmartRule::Liked { period: None } => c.liked,
        SmartRule::Liked { period: Some(p) } => {
            let Some((_, span)) = period_index
                .get(p)
                .and_then(|&idx| ctx.periods.get(idx))
                .copied()
            else {
                return false;
            };
            c.liked
                && c.added_at
                    .is_some_and(|at| at >= span.since && at < span.until)
        }
        SmartRule::FollowedArtist | SmartRule::HiResOnly | SmartRule::Explicit { .. } => true,
    });
    if !activity_ok {
        return false;
    }
    match &c.track {
        Some(track) => {
            ctx.content.allows_track(track) && matches_metadata(rules, track, ctx.followed)
        }
        None => true,
    }
}

/// Evaluates rules, merges play history and liked tracks, sorts, and caps candidates.
pub(super) fn evaluate_candidates(
    list: &CustomSmartList,
    history: Vec<TrackPlaySummary>,
    liked: Vec<TrackEntry>,
    ctx: &EvalContext<'_>,
    rng: &mut impl Rng,
) -> Vec<(TrackId, Option<Track>)> {
    let period_index: HashMap<SmartPeriod, usize> = ctx
        .periods
        .iter()
        .enumerate()
        .map(|(i, (p, _))| (*p, i))
        .collect();
    let period_count = ctx.periods.len();

    let mut by_id: HashMap<TrackId, usize> = HashMap::with_capacity(history.len() + liked.len());
    let mut candidates = Vec::with_capacity(history.len() + liked.len());
    for row in history {
        by_id.insert(row.track_id, candidates.len());
        candidates.push(Candidate {
            track_id: row.track_id,
            track: row.track,
            total_plays: row.total_plays,
            last_played: Some(row.last_played),
            period_plays: row.period_plays,
            liked: ctx.liked_ids.contains(&row.track_id),
            added_at: None,
        });
    }
    for entry in liked {
        if let Some(&idx) = by_id.get(&entry.track.id) {
            let c = &mut candidates[idx];
            c.liked = true;
            c.added_at = entry.added_at;
            if c.track.is_none() {
                c.track = Some(entry.track);
            }
        } else {
            by_id.insert(entry.track.id, candidates.len());
            candidates.push(Candidate {
                track_id: entry.track.id,
                track: Some(entry.track),
                total_plays: 0,
                last_played: None,
                period_plays: vec![0; period_count],
                liked: true,
                added_at: entry.added_at,
            });
        }
    }

    candidates.retain(|c| matches_candidate(c, &list.rules, &period_index, ctx));

    let rank_period_idx = list.rules.iter().find_map(|r| match r {
        SmartRule::PlayCount {
            op: PlayCountOp::AtLeast,
            period: Some(p),
            ..
        } => period_index.get(p).copied(),
        _ => None,
    });

    match list.sort {
        SmartSort::MostPlayed => {
            candidates.sort_by_key(|c| {
                let rank_plays = rank_period_idx.map_or(c.total_plays, |i| {
                    c.period_plays.get(i).copied().unwrap_or(0)
                });
                (
                    Reverse(rank_plays),
                    Reverse(c.total_plays),
                    Reverse(c.last_played.unwrap_or(i64::MIN)),
                    Reverse(c.added_at.unwrap_or(i64::MIN)),
                    c.track_id.0,
                )
            });
        }
        SmartSort::RecentlyPlayed => {
            candidates.sort_by_key(|c| {
                (
                    Reverse(c.last_played.unwrap_or(i64::MIN)),
                    Reverse(c.total_plays),
                    Reverse(c.added_at.unwrap_or(i64::MIN)),
                    c.track_id.0,
                )
            });
        }
        SmartSort::RecentlyLiked => {
            candidates.sort_by_key(|c| {
                (
                    Reverse(c.added_at.unwrap_or(i64::MIN)),
                    Reverse(c.total_plays),
                    Reverse(c.last_played.unwrap_or(i64::MIN)),
                    c.track_id.0,
                )
            });
        }
        SmartSort::Random => {
            candidates.shuffle(rng);
        }
    }

    let limit = list.limit as usize;
    let cap = limit.saturating_mul(2).min(limit.saturating_add(100));
    candidates.truncate(cap);
    candidates
        .into_iter()
        .map(|c| (c.track_id, c.track))
        .collect()
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::store::SmartList;
    use crate::tidal::models::{AlbumRef, ArtistRef};

    fn make_track(id: u64, artist_id: u64, hires: bool, explicit: bool) -> Track {
        Track {
            id: TrackId(id),
            title: format!("Track {id}"),
            version: None,
            duration: 200,
            artists: vec![ArtistRef {
                id: artist_id,
                name: format!("Artist {artist_id}"),
            }],
            album: AlbumRef {
                id: 1,
                title: "Album".into(),
                cover_url: None,
                cover_small_url: None,
                cover_large_url: None,
                color: None,
            },
            explicit,
            ai: false,
            hires,
            isrc: None,
        }
    }

    fn list(rules: Vec<SmartRule>, sort: SmartSort, limit: u32) -> CustomSmartList {
        CustomSmartList {
            id: "smart-custom-0123456789abcdef".into(),
            name: "Test".into(),
            rules,
            sort,
            limit,
        }
    }

    fn summary(
        id: u64,
        total: i64,
        last: i64,
        period_plays: Vec<i64>,
        hires: bool,
        explicit: bool,
    ) -> TrackPlaySummary {
        TrackPlaySummary {
            track_id: TrackId(id),
            track: Some(make_track(id, id * 10, hires, explicit)),
            total_plays: total,
            last_played: last,
            period_plays,
        }
    }

    #[test]
    fn evaluates_play_count_and_period_aware_most_played_sort() {
        let periods = [(
            SmartPeriod::LastDays { days: 7 },
            Span::since(1000 - 7 * DAY_MS),
        )];
        let history = vec![
            // 10 total plays, only 1 in period
            summary(1, 10, 999, vec![1], true, false),
            // 5 total plays, 5 in period
            summary(2, 5, 950, vec![5], true, false),
            // 8 total plays, 3 in period
            summary(3, 8, 980, vec![3], true, false),
        ];
        let spec = list(
            vec![SmartRule::PlayCount {
                op: PlayCountOp::AtLeast,
                count: 3,
                period: Some(SmartPeriod::LastDays { days: 7 }),
            }],
            SmartSort::MostPlayed,
            50,
        );
        let mut rng = StdRng::seed_from_u64(1);
        let empty = HashSet::new();
        let content = ContentFilter::default();
        let ctx = EvalContext {
            followed: &empty,
            liked_ids: &HashSet::new(),
            periods: &periods,
            now: 1000,
            content: &content,
        };
        let out = evaluate_candidates(&spec, history, vec![], &ctx, &mut rng);
        let ids: Vec<u64> = out.into_iter().map(|(id, _)| id.0).collect();
        assert_eq!(ids, [2, 3]);
    }

    #[test]
    fn evaluates_and_rules_metadata_and_likes() {
        let now = 200 * DAY_MS;
        let liked_period = SmartPeriod::Year { year: 2026 };
        let periods = [(
            liked_period,
            Span {
                since: 50 * DAY_MS,
                until: 150 * DAY_MS,
            },
        )];
        let history = vec![
            // Track 1: followed artist 10, hires, explicit=false, played recently
            summary(1, 4, 190 * DAY_MS, vec![0], true, false),
            // Track 2: followed artist 20, hires, explicit=true (rejected)
            summary(2, 4, 190 * DAY_MS, vec![0], true, true),
            // Track 3: artist 30 (not followed)
            summary(3, 4, 190 * DAY_MS, vec![0], true, false),
            // Track 4: followed artist 40, not hires (rejected)
            summary(4, 4, 190 * DAY_MS, vec![0], false, false),
        ];
        let liked = vec![
            TrackEntry {
                track: make_track(1, 10, true, false),
                added_at: Some(100 * DAY_MS),
            },
            // Missing added_at must not match Liked { period: Some(_) }
            TrackEntry {
                track: make_track(5, 50, true, false),
                added_at: None,
            },
            // Unplayed liked track matching all metadata + liked period
            TrackEntry {
                track: make_track(6, 60, true, false),
                added_at: Some(120 * DAY_MS),
            },
        ];
        let followed = HashSet::from([10, 20, 40, 50, 60]);
        let spec = list(
            vec![
                SmartRule::Liked {
                    period: Some(liked_period),
                },
                SmartRule::FollowedArtist,
                SmartRule::HiResOnly,
                SmartRule::Explicit { explicit: false },
            ],
            SmartSort::RecentlyLiked,
            10,
        );
        let mut rng = StdRng::seed_from_u64(1);
        let content = ContentFilter::default();
        let ctx = EvalContext {
            followed: &followed,
            liked_ids: &HashSet::new(),
            periods: &periods,
            now,
            content: &content,
        };
        let out = evaluate_candidates(&spec, history, liked, &ctx, &mut rng);
        let ids: Vec<u64> = out.into_iter().map(|(id, _)| id.0).collect();
        assert_eq!(ids, [6, 1]);
    }

    /// The ids are enough when the liked tracks only filter what was played (#456).
    #[test]
    fn liked_tracks_are_read_only_when_needed() {
        let played = SmartRule::PlayCount {
            op: PlayCountOp::AtLeast,
            count: 2,
            period: None,
        };
        let liked = |period| SmartRule::Liked { period };
        let need = |rules: Vec<SmartRule>, sort| liked_need(&list(rules, sort, 10));
        let most = SmartSort::MostPlayed;
        assert_eq!(need(vec![played.clone()], most), LikedNeed::Nothing);
        assert_eq!(
            need(vec![played.clone(), liked(None)], most),
            LikedNeed::Ids
        );
        let dated = liked(Some(SmartPeriod::LastDays { days: 7 }));
        assert_eq!(need(vec![played.clone(), dated], most), LikedNeed::Tracks);
        assert_eq!(
            need(vec![played.clone()], SmartSort::RecentlyLiked),
            LikedNeed::Tracks
        );
        assert_eq!(need(vec![liked(None)], most), LikedNeed::Tracks);
        let never = SmartRule::PlayCount {
            op: PlayCountOp::AtMost,
            count: 0,
            period: None,
        };
        assert_eq!(need(vec![never, liked(None)], most), LikedNeed::Tracks);

        let history = vec![
            summary(1, 5, 100, vec![], false, false),
            summary(2, 9, 100, vec![], false, false),
            summary(3, 1, 100, vec![], false, false),
        ];
        let ctx = EvalContext {
            followed: &HashSet::new(),
            liked_ids: &HashSet::from([TrackId(1), TrackId(3), TrackId(4)]),
            periods: &[],
            now: 1_000,
            content: &ContentFilter::default(),
        };
        let spec = list(vec![played, liked(None)], most, 10);
        let out = evaluate_candidates(&spec, history, vec![], &ctx, &mut StdRng::seed_from_u64(1));
        let ids: Vec<u64> = out.iter().map(|(id, _)| id.0).collect();
        assert_eq!(ids, [1]);
    }

    #[test]
    fn evaluates_recently_played_and_random_and_missing_metadata() {
        let history = vec![
            summary(1, 2, 100, vec![], false, false),
            summary(2, 5, 300, vec![], false, false),
            // Unknown metadata stays a candidate so fetch can complete it
            TrackPlaySummary {
                track_id: TrackId(3),
                track: None,
                total_plays: 1,
                last_played: 200,
                period_plays: vec![],
            },
        ];
        let spec = list(vec![SmartRule::HiResOnly], SmartSort::RecentlyPlayed, 50);
        let mut rng = StdRng::seed_from_u64(1);
        let empty = HashSet::new();
        let content = ContentFilter::default();
        let ctx = EvalContext {
            followed: &empty,
            liked_ids: &HashSet::new(),
            periods: &[],
            now: 500,
            content: &content,
        };
        let out = evaluate_candidates(&spec, history.clone(), vec![], &ctx, &mut rng);
        assert_eq!(out.iter().map(|(id, _)| id.0).collect::<Vec<_>>(), [3]);

        let random_spec = list(
            vec![SmartRule::Explicit { explicit: false }],
            SmartSort::Random,
            1,
        );
        let out_rand = evaluate_candidates(&random_spec, history, vec![], &ctx, &mut rng);
        // limit=1 -> candidate_cap = min(2, 101) = 2
        assert_eq!(out_rand.len(), 2);
    }

    #[test]
    fn presets_reproduce_builtin_lists() {
        let now = 365 * DAY_MS;
        let presets = crate::store::smart_list_presets();
        let store = Store::in_memory().unwrap();

        let history = [
            summary(1, 6, now - 200 * DAY_MS, vec![0, 0], false, false), // forgotten
            summary(2, 5, now - 2 * DAY_MS, vec![5, 5], false, false),   // top & repeat
            summary(3, 2, now - 10 * DAY_MS, vec![2, 0], false, false),  // top only
        ];
        let liked = vec![
            TrackEntry {
                track: make_track(4, 40, false, false),
                added_at: Some(now - DAY_MS),
            },
            TrackEntry {
                track: make_track(2, 20, false, false),
                added_at: Some(now),
            },
        ];

        for preset in presets {
            let spec = list(preset.rules, preset.sort, preset.limit);
            let period_keys = collect_periods(&spec.rules);
            let periods: Vec<(SmartPeriod, Span)> = period_keys
                .iter()
                .map(|&p| (p, resolve_period(&store, p, now).unwrap()))
                .collect();
            let mut rng = StdRng::seed_from_u64(1);

            let history_for_case: Vec<TrackPlaySummary> = history
                .iter()
                .map(|h| {
                    let period_plays = periods
                        .iter()
                        .map(|(_, span)| {
                            if h.last_played >= span.since && h.last_played < span.until {
                                h.total_plays
                            } else {
                                0
                            }
                        })
                        .collect();
                    TrackPlaySummary {
                        period_plays,
                        ..h.clone()
                    }
                })
                .collect();

            let liked_for_case = if liked_need(&spec) == LikedNeed::Tracks {
                liked.clone()
            } else {
                vec![]
            };
            let empty = HashSet::new();
            let content = ContentFilter::default();
            let ctx = EvalContext {
                followed: &empty,
                liked_ids: &HashSet::new(),
                periods: &periods,
                now,
                content: &content,
            };
            let out = evaluate_candidates(&spec, history_for_case, liked_for_case, &ctx, &mut rng);
            let ids: Vec<u64> = out.into_iter().map(|(id, _)| id.0).collect();
            match preset.list {
                SmartList::TopMonth => assert_eq!(ids, [2, 3]),
                SmartList::OnRepeat => assert_eq!(ids, [2]),
                SmartList::Forgotten => assert_eq!(ids, [1]),
                SmartList::NeverPlayed => assert_eq!(ids, [4]),
            }
        }
    }
}
