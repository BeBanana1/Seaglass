//! Custom smart playlists built from rules (#153): typed rule definitions,
//! validation, SQLite persistence (`smart_lists` table), and single-pass history summary.

use std::fmt::Write as _;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::smart::SmartList;
use super::stats::{Span, parse_track};
use super::{Result, Store, StoreError};
use crate::i18n::{tr, trf};
use crate::tidal::models::{Track, TrackId};

pub const MAX_CUSTOM_SMART_LISTS: usize = 50;
pub const MAX_SMART_RULES: usize = 20;
pub const MAX_SMART_NAME_CHARS: usize = 100;
pub const MAX_SMART_LIMIT: u32 = 500;
pub const DEFAULT_SMART_LIMIT: u32 = 50;
pub const MAX_PERIOD_DAYS: u32 = 3650;
pub const MAX_PERIOD_MONTHS: u32 = 120;
pub const MIN_PERIOD_YEAR: i32 = 1970;
pub const MAX_PERIOD_YEAR: i32 = 2100;
pub const MAX_PLAY_COUNT: u32 = 100_000;

const ID_PREFIX: &str = "smart-custom-";
const ID_HEX_LEN: usize = 16;

pub(super) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS smart_lists (
        id         TEXT PRIMARY KEY,
        name       TEXT NOT NULL,
        json       TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
";

/// Rolling or calendar period for play-count and like-date rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum SmartPeriod {
    LastDays { days: u32 },
    LastMonths { months: u32 },
    Year { year: i32 },
}

/// Comparison operator for `SmartRule::PlayCount`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum PlayCountOp {
    AtLeast,
    AtMost,
}

/// Rule matching tracks when all rules in a list hold (AND).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum SmartRule {
    PlayCount {
        op: PlayCountOp,
        count: u32,
        period: Option<SmartPeriod>,
    },
    NotPlayedFor {
        months: u32,
    },
    Liked {
        period: Option<SmartPeriod>,
    },
    FollowedArtist,
    HiResOnly,
    Explicit {
        explicit: bool,
    },
}

/// Sort order applied after filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum SmartSort {
    MostPlayed,
    RecentlyPlayed,
    RecentlyLiked,
    Random,
}

/// Saved custom smart playlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct CustomSmartList {
    pub id: String,
    pub name: String,
    pub rules: Vec<SmartRule>,
    pub sort: SmartSort,
    pub limit: u32,
}

/// Payload sent by the UI when creating or updating a custom smart playlist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct CustomSmartListInput {
    pub name: String,
    pub rules: Vec<SmartRule>,
    pub sort: SmartSort,
    pub limit: u32,
}

/// Built-in smart playlist expressed as a rule template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct SmartPreset {
    pub list: SmartList,
    pub rules: Vec<SmartRule>,
    pub sort: SmartSort,
    pub limit: u32,
}

/// Aggregated play counts per track from a single SQLite pass.
#[derive(Debug, Clone)]
pub struct TrackPlaySummary {
    pub track_id: TrackId,
    pub track: Option<Track>,
    pub total_plays: i64,
    pub last_played: i64,
    pub period_plays: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSpec {
    rules: Vec<SmartRule>,
    sort: SmartSort,
    limit: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum SmartRuleError {
    #[error("{}", tr("nom de liste manquant", "list name is required"))]
    EmptyName,
    #[error("{}", tr("ajoutez au moins une règle", "add at least one rule"))]
    NoRules,
    #[error(
        "{}",
        trf!(
            "trop de règles ({}, maximum {MAX_SMART_RULES})",
            "too many rules ({}, maximum {MAX_SMART_RULES})",
            .0
        )
    )]
    TooManyRules(usize),
    #[error(
        "{}",
        trf!(
            "nombre maximum de listes intelligentes atteint ({MAX_CUSTOM_SMART_LISTS})",
            "maximum number of smart lists reached ({MAX_CUSTOM_SMART_LISTS})"
        )
    )]
    TooManyLists,
    #[error("{}", tr("nombre d'écoutes invalide", "invalid play count"))]
    InvalidCount,
    #[error("{}", tr("période invalide", "invalid period"))]
    InvalidPeriod,
    #[error(
        "{}",
        trf!(
            "la limite doit être comprise entre 1 et {MAX_SMART_LIMIT}",
            "limit must be between 1 and {MAX_SMART_LIMIT}"
        )
    )]
    InvalidLimit,
    #[error(
        "{}",
        tr("identifiant de liste intelligente invalide", "invalid smart list ID")
    )]
    InvalidId,
    #[error("{}", tr("liste intelligente introuvable", "smart list not found"))]
    NotFound,
    #[error("{0}")]
    Store(#[from] StoreError),
}

/// True iff `id` has the `smart-custom-<16 lowercase hex>` shape.
pub fn is_custom_smart_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix(ID_PREFIX) else {
        return false;
    };
    rest.len() == ID_HEX_LEN && rest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn generate_custom_smart_id() -> String {
    let bytes: [u8; 8] = rand::random();
    let mut id = String::with_capacity(ID_PREFIX.len() + ID_HEX_LEN);
    id.push_str(ID_PREFIX);
    for b in bytes {
        let _ = write!(id, "{b:02x}");
    }
    id
}

fn validate_period(period: SmartPeriod) -> std::result::Result<(), SmartRuleError> {
    let ok = match period {
        SmartPeriod::LastDays { days } => (1..=MAX_PERIOD_DAYS).contains(&days),
        SmartPeriod::LastMonths { months } => (1..=MAX_PERIOD_MONTHS).contains(&months),
        SmartPeriod::Year { year } => (MIN_PERIOD_YEAR..=MAX_PERIOD_YEAR).contains(&year),
    };
    ok.then_some(()).ok_or(SmartRuleError::InvalidPeriod)
}

/// Validates and normalizes user input before saving.
pub fn validate_input(
    input: CustomSmartListInput,
) -> std::result::Result<CustomSmartListInput, SmartRuleError> {
    let name: String = input
        .name
        .trim()
        .chars()
        .take(MAX_SMART_NAME_CHARS)
        .collect();
    if name.is_empty() {
        return Err(SmartRuleError::EmptyName);
    }
    if input.rules.is_empty() {
        return Err(SmartRuleError::NoRules);
    }
    if input.rules.len() > MAX_SMART_RULES {
        return Err(SmartRuleError::TooManyRules(input.rules.len()));
    }
    for rule in &input.rules {
        match *rule {
            SmartRule::PlayCount { op, count, period } => {
                let min = match op {
                    PlayCountOp::AtLeast => 1,
                    PlayCountOp::AtMost => 0,
                };
                if !(min..=MAX_PLAY_COUNT).contains(&count) {
                    return Err(SmartRuleError::InvalidCount);
                }
                if let Some(p) = period {
                    validate_period(p)?;
                }
            }
            SmartRule::NotPlayedFor { months } => {
                if !(1..=MAX_PERIOD_MONTHS).contains(&months) {
                    return Err(SmartRuleError::InvalidPeriod);
                }
            }
            SmartRule::Liked { period } => {
                if let Some(p) = period {
                    validate_period(p)?;
                }
            }
            SmartRule::FollowedArtist | SmartRule::HiResOnly | SmartRule::Explicit { .. } => {}
        }
    }
    if !(1..=MAX_SMART_LIMIT).contains(&input.limit) {
        return Err(SmartRuleError::InvalidLimit);
    }
    Ok(CustomSmartListInput {
        name,
        rules: input.rules,
        sort: input.sort,
        limit: input.limit,
    })
}

/// Rule templates matching the four built-in smart playlists (#383).
pub fn presets() -> Vec<SmartPreset> {
    vec![
        SmartPreset {
            list: SmartList::TopMonth,
            rules: vec![SmartRule::PlayCount {
                op: PlayCountOp::AtLeast,
                count: 1,
                period: Some(SmartPeriod::LastDays { days: 30 }),
            }],
            sort: SmartSort::MostPlayed,
            limit: DEFAULT_SMART_LIMIT,
        },
        SmartPreset {
            list: SmartList::OnRepeat,
            rules: vec![SmartRule::PlayCount {
                op: PlayCountOp::AtLeast,
                count: 3,
                period: Some(SmartPeriod::LastDays { days: 7 }),
            }],
            sort: SmartSort::MostPlayed,
            limit: DEFAULT_SMART_LIMIT,
        },
        SmartPreset {
            list: SmartList::Forgotten,
            rules: vec![
                SmartRule::PlayCount {
                    op: PlayCountOp::AtLeast,
                    count: 5,
                    period: None,
                },
                SmartRule::NotPlayedFor { months: 6 },
            ],
            sort: SmartSort::MostPlayed,
            limit: DEFAULT_SMART_LIMIT,
        },
        SmartPreset {
            list: SmartList::NeverPlayed,
            rules: vec![
                SmartRule::Liked { period: None },
                SmartRule::PlayCount {
                    op: PlayCountOp::AtMost,
                    count: 0,
                    period: None,
                },
            ],
            sort: SmartSort::RecentlyLiked,
            limit: 100,
        },
    ]
}

fn build_list(id: String, name: String, json: &str) -> Option<CustomSmartList> {
    match serde_json::from_str::<StoredSpec>(json) {
        Ok(spec) => Some(CustomSmartList {
            id,
            name,
            rules: spec.rules,
            sort: spec.sort,
            limit: spec.limit,
        }),
        Err(e) => {
            tracing::warn!("unreadable custom smart list {id}: {e}");
            None
        }
    }
}

impl Store {
    /// All custom smart playlists, oldest first.
    pub fn custom_smart_lists(&self) -> Result<Vec<CustomSmartList>> {
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let mut stmt = db
            .conn
            .prepare("SELECT id, name, json FROM smart_lists ORDER BY created_at ASC, id ASC")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, json) = row?;
            if let Some(list) = build_list(id, name, &json) {
                out.push(list);
            }
        }
        Ok(out)
    }

    /// Reads one custom smart playlist by id (`None` if absent or malformed).
    pub fn custom_smart_list(&self, id: &str) -> Result<Option<CustomSmartList>> {
        if !is_custom_smart_id(id) {
            return Ok(None);
        }
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let mut stmt = db
            .conn
            .prepare("SELECT id, name, json FROM smart_lists WHERE id = ?1")?;
        let mut rows = stmt.query_map([id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        match rows.next() {
            Some(row) => {
                let (id, name, json) = row?;
                Ok(build_list(id, name, &json))
            }
            None => Ok(None),
        }
    }

    pub fn create_custom_smart_list(
        &self,
        input: CustomSmartListInput,
        now_ms: i64,
    ) -> std::result::Result<CustomSmartList, SmartRuleError> {
        let input = validate_input(input)?;
        let spec = StoredSpec {
            rules: input.rules,
            sort: input.sort,
            limit: input.limit,
        };
        let json = serde_json::to_string(&spec).map_err(StoreError::from)?;
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let count: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM smart_lists", [], |r| r.get(0))
            .map_err(StoreError::from)?;
        if count >= MAX_CUSTOM_SMART_LISTS as i64 {
            return Err(SmartRuleError::TooManyLists);
        }
        let id = generate_custom_smart_id();
        db.conn
            .execute(
                "INSERT INTO smart_lists (id, name, json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                params![id, input.name, json, now_ms],
            )
            .map_err(StoreError::from)?;
        Ok(CustomSmartList {
            id,
            name: input.name,
            rules: spec.rules,
            sort: spec.sort,
            limit: spec.limit,
        })
    }

    pub fn update_custom_smart_list(
        &self,
        id: &str,
        input: CustomSmartListInput,
        now_ms: i64,
    ) -> std::result::Result<CustomSmartList, SmartRuleError> {
        if !is_custom_smart_id(id) {
            return Err(SmartRuleError::InvalidId);
        }
        let input = validate_input(input)?;
        let spec = StoredSpec {
            rules: input.rules,
            sort: input.sort,
            limit: input.limit,
        };
        let json = serde_json::to_string(&spec).map_err(StoreError::from)?;
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let changed = db
            .conn
            .execute(
                "UPDATE smart_lists SET name = ?2, json = ?3, updated_at = ?4 WHERE id = ?1",
                params![id, input.name, json, now_ms],
            )
            .map_err(StoreError::from)?;
        if changed == 0 {
            return Err(SmartRuleError::NotFound);
        }
        Ok(CustomSmartList {
            id: id.to_owned(),
            name: input.name,
            rules: spec.rules,
            sort: spec.sort,
            limit: spec.limit,
        })
    }

    pub fn delete_custom_smart_list(&self, id: &str) -> Result<bool> {
        if !is_custom_smart_id(id) {
            return Ok(false);
        }
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let changed = db
            .conn
            .execute("DELETE FROM smart_lists WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    /// Aggregates total plays, last play time, and per-span play counts in one pass.
    pub fn play_history_summary(&self, period_spans: &[Span]) -> Result<Vec<TrackPlaySummary>> {
        let mut sql = String::from("SELECT p.track_id, t.json, COUNT(*), MAX(p.played_at)");
        let mut args: Vec<i64> = Vec::with_capacity(period_spans.len() * 2);
        for (i, span) in period_spans.iter().enumerate() {
            let p1 = i * 2 + 1;
            let p2 = p1 + 1;
            let _ = write!(
                sql,
                ", SUM(CASE WHEN p.played_at >= ?{p1} AND p.played_at < ?{p2} THEN 1 ELSE 0 END)"
            );
            args.push(span.since);
            args.push(span.until);
        }
        sql.push_str(
            " FROM plays p LEFT JOIN played_tracks t ON t.id = p.track_id GROUP BY p.track_id",
        );

        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let mut stmt = db.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
            let mut period_plays = Vec::with_capacity(period_spans.len());
            for i in 0..period_spans.len() {
                period_plays.push(r.get::<_, i64>(4 + i)?);
            }
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                period_plays,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, json, total_plays, last_played, period_plays) = row?;
            out.push(TrackPlaySummary {
                track_id: TrackId(id as u64),
                track: parse_track(json),
                total_plays,
                last_played,
                period_plays,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::plays::tests::play;
    use super::*;

    fn sample_input(name: &str) -> CustomSmartListInput {
        CustomSmartListInput {
            name: name.into(),
            rules: vec![SmartRule::HiResOnly],
            sort: SmartSort::MostPlayed,
            limit: 50,
        }
    }

    #[test]
    fn custom_id_format_is_checked() {
        let id = generate_custom_smart_id();
        assert!(is_custom_smart_id(&id));
        assert!(id.starts_with("smart-custom-"));
        assert!(!is_custom_smart_id("smart-top-month"));
        assert!(!is_custom_smart_id("smart-custom-short"));
        assert!(!is_custom_smart_id("smart-custom-0123456789ABCDEF"));
        assert!(!is_custom_smart_id("smart-custom-0123456789abcdeg"));
    }

    #[test]
    fn validates_name_rules_periods_and_limit() {
        let ok = validate_input(CustomSmartListInput {
            name: format!("  {}  ", "a".repeat(MAX_SMART_NAME_CHARS + 10)),
            rules: vec![SmartRule::PlayCount {
                op: PlayCountOp::AtMost,
                count: 0,
                period: Some(SmartPeriod::Year { year: 2025 }),
            }],
            sort: SmartSort::Random,
            limit: 25,
        })
        .unwrap();
        assert_eq!(ok.name.chars().count(), MAX_SMART_NAME_CHARS);

        assert!(matches!(
            validate_input(sample_input("   ")),
            Err(SmartRuleError::EmptyName)
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                rules: vec![],
                ..sample_input("x")
            }),
            Err(SmartRuleError::NoRules)
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                rules: vec![SmartRule::HiResOnly; MAX_SMART_RULES + 1],
                ..sample_input("x")
            }),
            Err(SmartRuleError::TooManyRules(_))
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                rules: vec![SmartRule::PlayCount {
                    op: PlayCountOp::AtLeast,
                    count: 0,
                    period: None,
                }],
                ..sample_input("x")
            }),
            Err(SmartRuleError::InvalidCount)
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                rules: vec![SmartRule::NotPlayedFor { months: 0 }],
                ..sample_input("x")
            }),
            Err(SmartRuleError::InvalidPeriod)
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                rules: vec![SmartRule::Liked {
                    period: Some(SmartPeriod::Year { year: 1800 }),
                }],
                ..sample_input("x")
            }),
            Err(SmartRuleError::InvalidPeriod)
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                limit: 0,
                ..sample_input("x")
            }),
            Err(SmartRuleError::InvalidLimit)
        ));
        assert!(matches!(
            validate_input(CustomSmartListInput {
                limit: MAX_SMART_LIMIT + 1,
                ..sample_input("x")
            }),
            Err(SmartRuleError::InvalidLimit)
        ));
    }

    #[test]
    fn presets_are_valid() {
        let all = presets();
        assert_eq!(all.len(), 4);
        for preset in all {
            assert!(
                validate_input(CustomSmartListInput {
                    name: "Preset".into(),
                    rules: preset.rules,
                    sort: preset.sort,
                    limit: preset.limit,
                })
                .is_ok()
            );
        }
    }

    #[test]
    fn crud_lifecycle_and_cap() {
        let store = Store::in_memory().unwrap();
        assert!(store.custom_smart_lists().unwrap().is_empty());

        let created = store
            .create_custom_smart_list(sample_input("  Hi-Res  "), 100)
            .unwrap();
        assert!(is_custom_smart_id(&created.id));
        assert_eq!(created.name, "Hi-Res");
        assert_eq!(
            store.custom_smart_list(&created.id).unwrap(),
            Some(created.clone())
        );

        let updated = store
            .update_custom_smart_list(
                &created.id,
                CustomSmartListInput {
                    name: "Updated".into(),
                    rules: vec![
                        SmartRule::FollowedArtist,
                        SmartRule::Explicit { explicit: false },
                    ],
                    sort: SmartSort::RecentlyPlayed,
                    limit: 80,
                },
                200,
            )
            .unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.name, "Updated");
        assert_eq!(updated.limit, 80);
        assert_eq!(store.custom_smart_lists().unwrap(), vec![updated.clone()]);

        assert!(matches!(
            store.update_custom_smart_list("smart-custom-0000000000000000", sample_input("x"), 300),
            Err(SmartRuleError::NotFound)
        ));
        assert!(matches!(
            store.update_custom_smart_list("bad-id", sample_input("x"), 300),
            Err(SmartRuleError::InvalidId)
        ));

        assert!(store.delete_custom_smart_list(&created.id).unwrap());
        assert!(!store.delete_custom_smart_list(&created.id).unwrap());
        assert!(store.custom_smart_lists().unwrap().is_empty());

        for i in 0..MAX_CUSTOM_SMART_LISTS {
            store
                .create_custom_smart_list(sample_input(&format!("List {i}")), i as i64)
                .unwrap();
        }
        assert!(matches!(
            store.create_custom_smart_list(sample_input("Overflow"), 999),
            Err(SmartRuleError::TooManyLists)
        ));
    }

    #[test]
    fn play_history_summary_counts_spans_in_one_pass() {
        let store = Store::in_memory().unwrap();
        for (t, at) in [(1, 10), (1, 50), (1, 150), (2, 120)] {
            play(&store, t, 10, at);
        }
        let spans = [
            Span::since(100),
            Span {
                since: 40,
                until: 130,
            },
        ];
        let mut rows = store.play_history_summary(&spans).unwrap();
        rows.sort_by_key(|r| r.track_id.0);
        assert_eq!(rows.len(), 2);

        assert_eq!(rows[0].track_id, TrackId(1));
        assert_eq!(rows[0].total_plays, 3);
        assert_eq!(rows[0].last_played, 150);
        assert_eq!(rows[0].period_plays, vec![1, 1]);
        assert!(rows[0].track.is_some());

        assert_eq!(rows[1].track_id, TrackId(2));
        assert_eq!(rows[1].total_plays, 1);
        assert_eq!(rows[1].last_played, 120);
        assert_eq!(rows[1].period_plays, vec![1, 1]);
    }
}
