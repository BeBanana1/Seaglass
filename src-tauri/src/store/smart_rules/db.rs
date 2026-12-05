//! SQLite persistence and single-pass history aggregation for custom smart playlists (#153).

use std::fmt::Write as _;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{
    CustomSmartList, CustomSmartListInput, MAX_CUSTOM_SMART_LISTS, SmartRule, SmartRuleError,
    SmartSort, TrackPlaySummary, generate_custom_smart_id, is_custom_smart_id, validate_input,
};
use crate::store::stats::{Span, parse_track};
use crate::store::{Result, Store, StoreError};
use crate::tidal::models::TrackId;

pub(in crate::store) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS smart_lists (
        id         TEXT PRIMARY KEY,
        name       TEXT NOT NULL,
        json       TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSpec {
    rules: Vec<SmartRule>,
    sort: SmartSort,
    limit: u32,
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

        let raw = {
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
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let out = raw
            .into_iter()
            .map(
                |(id, json, total_plays, last_played, period_plays)| TrackPlaySummary {
                    track_id: TrackId(id as u64),
                    track: parse_track(json),
                    total_plays,
                    last_played,
                    period_plays,
                },
            )
            .collect();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::plays::tests::play;

    fn sample_input(name: &str) -> CustomSmartListInput {
        CustomSmartListInput {
            name: name.into(),
            rules: vec![SmartRule::HiResOnly],
            sort: SmartSort::MostPlayed,
            limit: 50,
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
