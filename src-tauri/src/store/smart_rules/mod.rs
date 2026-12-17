//! Custom smart playlists built from rules (#153): typed rule definitions,
//! validation, presets, and SQLite persistence (`db`).

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::StoreError;
use super::smart::SmartList;
use crate::i18n::{tr, trf};
use crate::tidal::models::{Track, TrackId};

mod db;

pub(super) use db::SCHEMA;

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

pub(super) fn generate_custom_smart_id() -> String {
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

/// Rule templates matching the four built-in smart playlists (gitea#383).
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

#[cfg(test)]
mod tests {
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
}
