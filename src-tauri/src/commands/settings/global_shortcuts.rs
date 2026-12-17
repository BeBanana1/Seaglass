//! Global keyboard shortcuts (gitea#413): combinations chosen by the user, active even
//! when the window does not have focus. This module only keeps the setting and its reading
//! (pure logic, tested); the registration with the system is in
//! `integrations::hotkeys` (desktop).
//!
//! A combination is written as the UI builds it from `KeyboardEvent.code`:
//! modifiers then key, separated by `+` (`Ctrl+Alt+Space`, `Ctrl+Shift+KeyL`). It is the
//! format that `global-hotkey` reads.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum GlobalAction {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    /// Like or unlike the current track: run by the UI (action registry).
    Like,
    ShowWindow,
}

impl GlobalAction {
    pub const ALL: [GlobalAction; 7] = [
        GlobalAction::PlayPause,
        GlobalAction::Next,
        GlobalAction::Previous,
        GlobalAction::VolumeUp,
        GlobalAction::VolumeDown,
        GlobalAction::Like,
        GlobalAction::ShowWindow,
    ];

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| {
            serde_json::to_value(a)
                .ok()
                .and_then(|v| v.as_str().map(|s| s == key))
                == Some(true)
        })
    }
}

/// Disabled by default; the proposed combinations all go through Ctrl+Alt, which the app's
/// internal shortcuts do not use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct GlobalShortcuts {
    pub enabled: bool,
    /// Action without a combination: absent.
    #[serde(deserialize_with = "bindings")]
    pub bindings: BTreeMap<GlobalAction, String>,
}

impl Default for GlobalShortcuts {
    fn default() -> Self {
        let bindings = [
            (GlobalAction::PlayPause, "Ctrl+Alt+Space"),
            (GlobalAction::Next, "Ctrl+Alt+ArrowRight"),
            (GlobalAction::Previous, "Ctrl+Alt+ArrowLeft"),
            (GlobalAction::VolumeUp, "Ctrl+Alt+ArrowUp"),
            (GlobalAction::VolumeDown, "Ctrl+Alt+ArrowDown"),
            (GlobalAction::Like, "Ctrl+Alt+KeyL"),
            (GlobalAction::ShowWindow, "Ctrl+Alt+KeyS"),
        ];
        Self {
            enabled: false,
            bindings: bindings
                .into_iter()
                .map(|(a, k)| (a, k.to_owned()))
                .collect(),
        }
    }
}

/// Maximum length of a combination (`Ctrl+Alt+Shift+Super+NumpadMultiply` is 35).
const MAX_LEN: usize = 64;

/// Recognized modifiers; Shift alone is not enough (it is used for typing).
const STRONG_MODIFIERS: [&str; 3] = ["CTRL", "ALT", "SUPER"];
const MODIFIERS: [&str; 4] = ["CTRL", "ALT", "SUPER", "SHIFT"];

/// Well-formed combination: known modifiers first, including Ctrl, Alt or Super, then a
/// single key. Whether the key exists is for `global-hotkey` to say at registration.
pub fn is_valid(keys: &str) -> bool {
    if keys.is_empty() || keys.len() > MAX_LEN || !keys.is_ascii() {
        return false;
    }
    let parts: Vec<String> = keys.split('+').map(str::to_ascii_uppercase).collect();
    let Some((key, mods)) = parts.split_last() else {
        return false;
    };
    if key.is_empty()
        || !key.chars().all(|c| c.is_ascii_alphanumeric())
        || MODIFIERS.contains(&key.as_str())
    {
        return false;
    }
    let mut seen = Vec::new();
    for m in mods {
        if !MODIFIERS.contains(&m.as_str()) || seen.contains(m) {
            return false;
        }
        seen.push(m.clone());
    }
    seen.iter().any(|m| STRONG_MODIFIERS.contains(&m.as_str()))
}

/// Same combination written differently (case, order of the modifiers).
fn canonical(keys: &str) -> (Vec<String>, String) {
    let mut parts: Vec<String> = keys.split('+').map(str::to_ascii_uppercase).collect();
    let key = parts.pop().unwrap_or_default();
    parts.sort();
    (parts, key)
}

/// Tolerant reading: an unknown action (newer version), a malformed combination or one
/// already taken by a previous action is left aside rather than making all the
/// interface settings unreadable.
fn bindings<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<GlobalAction, String>, D::Error> {
    let raw = BTreeMap::<String, String>::deserialize(d)?;
    Ok(clean(raw))
}

fn clean(raw: BTreeMap<String, String>) -> BTreeMap<GlobalAction, String> {
    let mut out = BTreeMap::new();
    let mut taken = Vec::new();
    for action in GlobalAction::ALL {
        let Some(keys) = raw
            .iter()
            .find(|(k, _)| GlobalAction::from_key(k) == Some(action))
            .map(|(_, v)| v.trim())
        else {
            continue;
        };
        if !is_valid(keys) {
            continue;
        }
        let c = canonical(keys);
        if taken.contains(&c) {
            continue;
        }
        taken.push(c);
        out.insert(action, keys.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default_with_one_combination_per_action() {
        let d = GlobalShortcuts::default();
        assert!(!d.enabled);
        assert_eq!(d.bindings.len(), GlobalAction::ALL.len());
        assert!(d.bindings.values().all(|k| is_valid(k)));
    }

    #[test]
    fn needs_a_strong_modifier_and_one_key() {
        assert!(is_valid("Ctrl+Alt+Space"));
        assert!(is_valid("Super+KeyM"));
        assert!(is_valid("alt+shift+F5"));
        assert!(!is_valid("Shift+KeyA"), "Shift alone is used for typing");
        assert!(!is_valid("KeyA"));
        assert!(!is_valid("Ctrl+Alt"));
        assert!(!is_valid("Ctrl+Ctrl+KeyA"));
        assert!(!is_valid("Ctrl+Hyper+KeyA"));
        assert!(!is_valid("Ctrl+"));
        assert!(!is_valid("Ctrl+Key A"));
        assert!(!is_valid(&format!("Ctrl+{}", "A".repeat(80))));
    }

    #[test]
    fn reads_what_the_ui_sends() {
        let json =
            r#"{"enabled":true,"bindings":{"playPause":"Ctrl+Alt+KeyP","like":"Ctrl+Shift+KeyL"}}"#;
        let s: GlobalShortcuts = serde_json::from_str(json).unwrap();
        assert!(s.enabled);
        assert_eq!(s.bindings.len(), 2);
        assert_eq!(s.bindings[&GlobalAction::Like], "Ctrl+Shift+KeyL");
        assert_eq!(serde_json::to_string(&s).unwrap(), json);
    }

    #[test]
    fn drops_unknown_invalid_and_duplicate_entries() {
        let json = r#"{"bindings":{
            "playPause":"Ctrl+Alt+KeyP",
            "next":"alt+ctrl+keyp",
            "previous":"KeyQ",
            "teleport":"Ctrl+Alt+KeyT",
            "showWindow":"Ctrl+Alt+KeyS"
        }}"#;
        let s: GlobalShortcuts = serde_json::from_str(json).unwrap();
        assert!(!s.enabled);
        let actions: Vec<_> = s.bindings.keys().copied().collect();
        assert_eq!(actions, [GlobalAction::PlayPause, GlobalAction::ShowWindow]);
    }

    #[test]
    fn missing_field_takes_the_defaults() {
        let s: GlobalShortcuts = serde_json::from_str("{}").unwrap();
        assert_eq!(s, GlobalShortcuts::default());
    }
}
