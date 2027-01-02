//! What goes through Pushkin's WebSocket (#35), as JSON. Pure, tested on messages received live.

use serde::Deserialize;

use crate::tidal::models::PlaybackTaken;

/// Longest device name kept (it ends up in a toast).
const MAX_DEVICE_CHARS: usize = 64;

/// What the client sends on an explicit Play; `started_at` in Unix ms.
pub(super) fn user_action(started_at: i64) -> String {
    serde_json::json!({ "type": "USER_ACTION", "payload": { "startedAt": started_at } }).to_string()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Incoming {
    Taken(PlaybackTaken),
    /// Fetch a new URL and reconnect.
    Reconnect,
    /// Anything else, kept by its type for the logs.
    Other(String),
}

#[derive(Deserialize)]
struct RawIncoming {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    payload: Option<RawNotification>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawNotification {
    #[serde(default)]
    client_display_name: Option<String>,
}

pub(super) fn parse(text: &str) -> Incoming {
    let Ok(raw) = serde_json::from_str::<RawIncoming>(text) else {
        return Incoming::Other("(not JSON)".to_owned());
    };
    match raw.kind.as_str() {
        "PRIVILEGED_SESSION_NOTIFICATION" => Incoming::Taken(PlaybackTaken {
            device: raw
                .payload
                .and_then(|p| p.client_display_name)
                .map(|name| {
                    name.trim()
                        .chars()
                        .take(MAX_DEVICE_CHARS)
                        .collect::<String>()
                })
                .filter(|name| !name.is_empty()),
        }),
        "RECONNECT" => Incoming::Reconnect,
        other => Incoming::Other(other.chars().take(64).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_action_is_the_sdk_message() {
        let sent: serde_json::Value =
            serde_json::from_str(&user_action(1_795_622_116_388)).unwrap();
        assert_eq!(
            sent,
            serde_json::json!({"type": "USER_ACTION", "payload": {"startedAt": 1_795_622_116_388_i64}})
        );
    }

    #[test]
    fn a_notification_names_the_other_device() {
        // As received from the official Android app on 2026-11-25.
        let text = r#"{"payload":{"clientDisplayName":"Android","sessionId":"3bd295a2-bd99-4013-899b-bf2da212c95f"},"type":"PRIVILEGED_SESSION_NOTIFICATION"}"#;
        assert_eq!(
            parse(text),
            Incoming::Taken(PlaybackTaken {
                device: Some("Android".to_owned())
            })
        );
    }

    #[test]
    fn a_notification_without_a_usable_name_still_counts() {
        for payload in [
            r#"{"type":"PRIVILEGED_SESSION_NOTIFICATION"}"#,
            r#"{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{"clientDisplayName":null}}"#,
            r#"{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{"clientDisplayName":"  "}}"#,
        ] {
            assert_eq!(
                parse(payload),
                Incoming::Taken(PlaybackTaken { device: None }),
                "{payload}"
            );
        }
        let long = format!(
            r#"{{"type":"PRIVILEGED_SESSION_NOTIFICATION","payload":{{"clientDisplayName":"{}"}}}}"#,
            "x".repeat(500)
        );
        let Incoming::Taken(PlaybackTaken { device: Some(name) }) = parse(&long) else {
            panic!("not a takeover");
        };
        assert_eq!(name.chars().count(), MAX_DEVICE_CHARS);
    }

    #[test]
    fn other_messages_are_told_apart() {
        assert_eq!(parse(r#"{"type":"RECONNECT"}"#), Incoming::Reconnect);
        assert_eq!(
            parse(r#"{"type":"SOMETHING_NEW","payload":{}}"#),
            Incoming::Other("SOMETHING_NEW".to_owned())
        );
        assert!(matches!(parse("not json"), Incoming::Other(_)));
    }
}
