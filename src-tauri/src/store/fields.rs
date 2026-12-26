//! Settings saved as one JSON value, read piece by piece: what this version does not know
//! (written by another version, or damaged) only costs its own field, its own item in a list,
//! or its own entry in a group of settings (an accent color, an equalizer profile). Read as a
//! whole, it used to bring every setting back to its default, and the next change then saved
//! those defaults over the pins, sorts and home layout.

use rusqlite::params;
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
        let saved = match serde_json::from_str(&json) {
            Ok(Value::Object(mut map)) => {
                migrate(&mut map);
                Value::Object(map)
            }
            _ => Value::Null,
        };
        self.recover(key, &json, saved)
    }

    /// The list `key`, without the items that cannot be read. Same errors as `load_fields`.
    pub fn load_list<T: DeserializeOwned>(&self, key: &str) -> Result<Vec<T>> {
        let Some(json) = self.setting_json(key)? else {
            return Ok(Vec::new());
        };
        let saved = match serde_json::from_str(&json) {
            Ok(list @ Value::Array(_)) => list,
            _ => Value::Null,
        };
        self.recover(key, &json, saved)
    }

    /// `T` from what can be read of `saved`, whose original text is `json`; `Null` if nothing can.
    fn recover<T: DeserializeOwned + Default>(
        &self,
        key: &str,
        json: &str,
        saved: Value,
    ) -> Result<T> {
        let mut unreadable = Vec::new();
        let value = match saved {
            Value::Null => None,
            saved => readable(saved, "", &reads::<T>, &mut unreadable),
        };
        if value.is_none() {
            unreadable = vec!["everything".to_owned()];
        }
        if !unreadable.is_empty() {
            self.keep_unreadable(key, json, &unreadable)?;
        }
        Ok(value
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    /// Copy of a value partly unreadable, under `<key>.unreadable`: the next save replaces the
    /// original. Logged once per value, not at every read.
    fn keep_unreadable(&self, key: &str, json: &str, fields: &[String]) -> Result<()> {
        let copy = format!("{key}.unreadable");
        if self.setting_json(&copy)?.as_deref() == Some(json) {
            return Ok(());
        }
        tracing::warn!(
            "{key}: unreadable, default used for {} (copy kept in {copy})",
            fields.join(", ")
        );
        let db = self.db.lock().map_err(|_| StoreError::Poisoned)?;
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

fn reads<T: DeserializeOwned>(value: &Value) -> bool {
    T::deserialize(value).is_ok()
}

/// What `reads` accepts of `value`, `None` if nothing. The name of each part left out goes into
/// `lost`, `path` being that of `value`.
///
/// A group of settings is taken apart entry by entry, at any depth. An item of a list is taken
/// whole or not at all: an equalizer profile without one of its filters would be another profile.
fn readable(
    value: Value,
    path: &str,
    reads: &dyn Fn(&Value) -> bool,
    lost: &mut Vec<String>,
) -> Option<Value> {
    if reads(&value) {
        return Some(value);
    }
    // Each part is tried with those already kept: two profiles may each be fine, but not both.
    match value {
        Value::Array(items) if reads(&Value::Array(Vec::new())) => {
            let mut kept = Vec::new();
            for item in items {
                kept.push(item);
                if !reads(&Value::Array(kept.clone())) {
                    kept.pop();
                }
            }
            lost.push(match path {
                "" => "some items".to_owned(),
                path => path.to_owned(),
            });
            Some(Value::Array(kept))
        }
        Value::Object(map) if reads(&Value::Object(Map::new())) => {
            let mut kept = Map::new();
            for (field, value) in map {
                let path = match path {
                    "" => field.clone(),
                    path => format!("{path}.{field}"),
                };
                let with_kept = |value: &Value| {
                    let mut trial = kept.clone();
                    trial.insert(field.clone(), value.clone());
                    reads(&Value::Object(trial))
                };
                if let Some(value) = readable(value, &path, &with_kept, lost) {
                    kept.insert(field, value);
                }
            }
            Some(Value::Object(kept))
        }
        _ => {
            lost.push(path.to_owned());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use std::collections::BTreeMap;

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
        rooms: BTreeMap<String, Color>,
        shelf: Shelf,
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Shelf {
        open: bool,
        boxes: Vec<Crate>,
    }

    /// Every field is needed.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Crate {
        id: u8,
        color: Color,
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
                size: 7,
                ..Sample::default()
            }
        );
        // Saved over: what could not be read is still in the copy.
        store.set_setting("sample", &sample).unwrap();
        let copy: Value = store.get_setting("sample.unreadable").unwrap().unwrap();
        assert_eq!(copy["color"], "green");
    }

    #[test]
    fn a_group_of_settings_only_loses_the_entry_that_cannot_be_read() {
        let store = store_with(
            r#"{"rooms":{"attic":"red","cellar":"green"},
                "shelf":{"open":true,"boxes":[{"id":1,"color":"red"},{"id":2,"color":"green"}]}}"#,
        );
        let sample: Sample = store.load_fields("sample", |_| {}).unwrap();
        assert_eq!(sample.rooms, BTreeMap::from([("attic".into(), Color::Red)]));
        // The box is dropped whole, not kept with another color.
        assert_eq!(
            sample.shelf,
            Shelf {
                open: true,
                boxes: vec![Crate {
                    id: 1,
                    color: Color::Red
                }]
            }
        );
    }

    #[test]
    fn names_what_was_left_out() {
        let value: Value = serde_json::from_str(
            r#"{"size":-1,"color":"red","rooms":{"cellar":"green"},"shelf":{"boxes":[1]}}"#,
        )
        .unwrap();
        let mut lost = Vec::new();
        readable(value, "", &reads::<Sample>, &mut lost).unwrap();
        lost.sort();
        assert_eq!(lost, ["rooms.cellar", "shelf.boxes", "size"]);
    }

    #[test]
    fn a_list_only_loses_the_items_that_cannot_be_read() {
        let store = store_with(r#"["red","green","blue"]"#);
        let colors: Vec<Color> = store.load_list("sample").unwrap();
        assert_eq!(colors, [Color::Red, Color::Blue]);
        let copy: Value = store.get_setting("sample.unreadable").unwrap().unwrap();
        assert_eq!(copy[1], "green");

        assert_eq!(store.load_list::<Color>("never saved").unwrap(), []);
        assert_eq!(store_with("{}").load_list::<Color>("sample").unwrap(), []);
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
