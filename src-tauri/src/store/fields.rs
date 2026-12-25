//! Settings saved as one JSON object, read field by field: a value this version does not know
//! (written by another version, or damaged) only costs its own field. Read as a whole, it used
//! to bring every setting back to its default, and the next change then saved those defaults
//! over the pins, sorts and home layout.

use rusqlite::{OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::{Result, Store, StoreError};

impl Store {
    /// The setting `key`, where a field that cannot be read takes its default. `migrate` renames
    /// the fields of older versions first. `T` needs `#[serde(default)]`.
    ///
    /// An error is a database that cannot be read, never a value: whoever is about to save must
    /// then stop, not write defaults over settings that are still there.
    pub fn load_fields<T: DeserializeOwned + Default>(
        &self,
        key: &str,
        migrate: impl FnOnce(&mut Map<String, Value>),
    ) -> Result<T> {
        let Some(json) = self.setting_json(key)? else {
            return Ok(T::default());
        };
        let (value, unreadable) = match serde_json::from_str(&json) {
            Ok(Value::Object(mut map)) => {
                migrate(&mut map);
                read_fields(map)
            }
            _ => (T::default(), vec!["everything".to_owned()]),
        };
        if !unreadable.is_empty() {
            self.keep_unreadable(key, &json, &unreadable)?;
        }
        Ok(value)
    }

    /// Copy of a value partly unreadable, under `<key>.unreadable`: the next save replaces the
    /// original. Logged once per value, not at every read.
    fn keep_unreadable(&self, key: &str, json: &str, fields: &[String]) -> Result<()> {
        let copy = format!("{key}.unreadable");
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
        let kept: Option<String> = db
            .conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [&copy], |r| r.get(0))
            .optional()?;
        if kept.as_deref() == Some(json) {
            return Ok(());
        }
        tracing::warn!(
            "{key}: unreadable, default used for {} (copy kept in {copy})",
            fields.join(", ")
        );
        db.conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![copy, json],
        )?;
        self.settings
            .lock()
            .map_err(|_| StoreError::Poisoned)?
            .insert(copy, Some(json.to_owned()));
        Ok(())
    }
}

/// `T` from the fields of `map` it can read, and the names of the others. Of a list, only the
/// unreadable items are left out.
fn read_fields<T: DeserializeOwned + Default>(map: Map<String, Value>) -> (T, Vec<String>) {
    if let Ok(value) = serde_json::from_value(Value::Object(map.clone())) {
        return (value, Vec::new());
    }
    let mut kept = Map::new();
    let mut unreadable = Vec::new();
    let reads = |kept: &Map<String, Value>, field: &str, value: Value| {
        let mut trial = kept.clone();
        trial.insert(field.to_owned(), value);
        serde_json::from_value::<T>(Value::Object(trial)).is_ok()
    };
    for (field, value) in map {
        if reads(&kept, &field, value.clone()) {
            kept.insert(field, value);
            continue;
        }
        if let Value::Array(items) = value {
            let items: Vec<Value> = items
                .into_iter()
                .filter(|item| reads(&kept, &field, Value::Array(vec![item.clone()])))
                .collect();
            if reads(&kept, &field, Value::Array(items.clone())) {
                kept.insert(field.clone(), Value::Array(items));
            }
        }
        unreadable.push(field);
    }
    (
        serde_json::from_value(Value::Object(kept)).unwrap_or_default(),
        unreadable,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Color {
        #[default]
        Blue,
        Red,
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Sample {
        color: Color,
        colors: Vec<Color>,
        size: u8,
    }

    fn store_with(json: &str) -> Store {
        let store = Store::in_memory().unwrap();
        let value: Value = serde_json::from_str(json).unwrap();
        store.set_setting("sample", &value).unwrap();
        store
    }

    #[test]
    fn an_unknown_value_only_costs_its_own_field() {
        let store = store_with(r#"{"color":"green","colors":["red","green","blue"],"size":7}"#);
        let sample: Sample = store.load_fields("sample", |_| {}).unwrap();
        assert_eq!(
            sample,
            Sample {
                color: Color::Blue,
                colors: vec![Color::Red, Color::Blue],
                size: 7
            }
        );
        // Saved over: what could not be read is still in the copy.
        store.set_setting("sample", &sample).unwrap();
        let copy: Value = store.get_setting("sample.unreadable").unwrap().unwrap();
        assert_eq!(copy["color"], "green");
    }

    #[test]
    fn a_readable_value_leaves_no_copy() {
        let store = store_with(r#"{"color":"red","fromALaterVersion":1}"#);
        let sample: Sample = store.load_fields("sample", |_| {}).unwrap();
        assert_eq!(sample.color, Color::Red);
        assert_eq!(
            store.get_setting::<Value>("sample.unreadable").unwrap(),
            None
        );
    }

    #[test]
    fn a_value_that_is_not_an_object_gives_the_defaults_and_is_kept() {
        let store = store_with("[1]");
        let sample: Sample = store.load_fields("sample", |_| {}).unwrap();
        assert_eq!(sample, Sample::default());
        assert!(
            store
                .get_setting::<Value>("sample.unreadable")
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn migrates_before_reading() {
        let store = store_with(r#"{"old":3}"#);
        let sample: Sample = store
            .load_fields("sample", |map| {
                if let Some(old) = map.remove("old") {
                    map.insert("size".into(), old);
                }
            })
            .unwrap();
        assert_eq!(sample.size, 3);
    }
}
