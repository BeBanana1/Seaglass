//! Remote control protocol encoding (`RemoteAction`) and incremental SSE parser (#176).

use serde::Deserialize;

use crate::i18n::tr;
use crate::player::volume::Volume;
use crate::player::{QueuePart, Repeat};

const MAX_SSE_BYTES: usize = 512 * 1024;

/// Playback or queue command sent to the linked computer over the local network (#176).
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
pub enum RemoteAction {
    SetPaused {
        paused: bool,
    },
    Next,
    Previous,
    Seek {
        seconds: f64,
    },
    Volume {
        level: u8,
    },
    Muted {
        muted: bool,
    },
    Shuffle {
        enabled: bool,
    },
    Repeat {
        mode: Repeat,
    },
    Jump {
        part: QueuePart,
        index: usize,
        #[cfg_attr(test, ts(type = "number"))]
        track_id: u64,
    },
    Remove {
        #[cfg_attr(test, ts(type = "number"))]
        track_id: u64,
    },
}

impl RemoteAction {
    /// Validates parameters and encodes the `(path, json_body)` expected by `jam/remote/api`.
    pub(crate) fn to_request(&self) -> Result<(&'static str, Option<Vec<u8>>), String> {
        let json = |value: serde_json::Value| serde_json::to_vec(&value).map_err(|e| e.to_string());
        match self {
            Self::SetPaused { paused } => Ok((
                "api/pause",
                Some(json(serde_json::json!({ "paused": paused }))?),
            )),
            Self::Next => Ok(("api/next", None)),
            Self::Previous => Ok(("api/previous", None)),
            Self::Seek { seconds } => {
                if !seconds.is_finite() || *seconds < 0.0 {
                    return Err(tr("position invalide", "invalid position").to_owned());
                }
                Ok((
                    "api/seek",
                    Some(json(serde_json::json!({ "seconds": seconds }))?),
                ))
            }
            Self::Volume { level } => {
                let valid = Volume::validate(*level).map_err(|e| e.to_string())?;
                Ok((
                    "api/volume",
                    Some(json(serde_json::json!({ "level": valid }))?),
                ))
            }
            Self::Muted { muted } => Ok((
                "api/mute",
                Some(json(serde_json::json!({ "muted": muted }))?),
            )),
            Self::Shuffle { enabled } => Ok((
                "api/shuffle",
                Some(json(serde_json::json!({ "enabled": enabled }))?),
            )),
            Self::Repeat { mode } => Ok((
                "api/repeat",
                Some(json(serde_json::json!({ "mode": mode }))?),
            )),
            Self::Jump {
                part,
                index,
                track_id,
            } => Ok((
                "api/jump",
                Some(json(serde_json::json!({
                    "part": part,
                    "index": index,
                    "trackId": track_id,
                }))?),
            )),
            Self::Remove { track_id } => Ok((
                "api/remove",
                Some(json(serde_json::json!({ "trackId": track_id }))?),
            )),
        }
    }
}

/// Bounded incremental parser for `text/event-stream` (`data:` payloads separated by blank lines).
#[derive(Debug, Default)]
pub(crate) struct SseParser {
    line_buf: Vec<u8>,
    data: String,
}

impl SseParser {
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, ()> {
        let mut events = Vec::new();
        for &byte in chunk {
            if byte == b'\n' {
                let line_len = self.line_buf.len();
                let slice = if self.line_buf.last() == Some(&b'\r') {
                    &self.line_buf[..line_len - 1]
                } else {
                    &self.line_buf[..]
                };
                if slice.is_empty() {
                    if !self.data.is_empty() {
                        events.push(std::mem::take(&mut self.data));
                    }
                } else if let Some(rest) = slice.strip_prefix(b"data:") {
                    let payload = rest.strip_prefix(b" ").unwrap_or(rest);
                    let text = std::str::from_utf8(payload).map_err(|_| ())?;
                    if self.data.len() + text.len() + 1 > MAX_SSE_BYTES {
                        return Err(());
                    }
                    if !self.data.is_empty() {
                        self.data.push('\n');
                    }
                    self.data.push_str(text);
                }
                self.line_buf.clear();
            } else {
                if self.line_buf.len() >= MAX_SSE_BYTES {
                    return Err(());
                }
                self.line_buf.push(byte);
            }
        }
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_actions_validate_and_encode() {
        assert_eq!(
            RemoteAction::SetPaused { paused: true }
                .to_request()
                .unwrap(),
            ("api/pause", Some(br#"{"paused":true}"#.to_vec()))
        );
        assert_eq!(RemoteAction::Next.to_request().unwrap(), ("api/next", None));
        assert_eq!(
            RemoteAction::Previous.to_request().unwrap(),
            ("api/previous", None)
        );
        assert_eq!(
            RemoteAction::Seek { seconds: 42.5 }.to_request().unwrap(),
            ("api/seek", Some(br#"{"seconds":42.5}"#.to_vec()))
        );
        assert!(RemoteAction::Seek { seconds: -1.0 }.to_request().is_err());
        assert!(
            RemoteAction::Seek { seconds: f64::NAN }
                .to_request()
                .is_err()
        );
        assert_eq!(
            RemoteAction::Volume { level: 75 }.to_request().unwrap(),
            ("api/volume", Some(br#"{"level":75}"#.to_vec()))
        );
        assert!(RemoteAction::Volume { level: 101 }.to_request().is_err());
        assert_eq!(
            RemoteAction::Muted { muted: true }.to_request().unwrap(),
            ("api/mute", Some(br#"{"muted":true}"#.to_vec()))
        );
        assert_eq!(
            RemoteAction::Shuffle { enabled: true }
                .to_request()
                .unwrap(),
            ("api/shuffle", Some(br#"{"enabled":true}"#.to_vec()))
        );
        assert_eq!(
            RemoteAction::Repeat { mode: Repeat::One }
                .to_request()
                .unwrap(),
            ("api/repeat", Some(br#"{"mode":"one"}"#.to_vec()))
        );
        let (path, body) = RemoteAction::Jump {
            part: QueuePart::Manual,
            index: 2,
            track_id: 99,
        }
        .to_request()
        .unwrap();
        assert_eq!(path, "api/jump");
        let parsed: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!({ "part": "manual", "index": 2, "trackId": 99 })
        );
        assert_eq!(
            RemoteAction::Remove { track_id: 99 }.to_request().unwrap(),
            ("api/remove", Some(br#"{"trackId":99}"#.to_vec()))
        );
        let jump: RemoteAction =
            serde_json::from_str(r#"{"kind":"jump","part":"manual","index":2,"trackId":99}"#)
                .unwrap();
        assert_eq!(
            jump,
            RemoteAction::Jump {
                part: QueuePart::Manual,
                index: 2,
                track_id: 99
            }
        );
        let remove: RemoteAction =
            serde_json::from_str(r#"{"kind":"remove","trackId":99}"#).unwrap();
        assert_eq!(remove, RemoteAction::Remove { track_id: 99 });
    }

    #[test]
    fn sse_parser_handles_chunks_crlf_pings_and_overflow() {
        let mut parser = SseParser::default();
        assert!(
            parser
                .push(b"retry: 3000\r\n\r\n: ping\n\n")
                .unwrap()
                .is_empty()
        );
        assert!(parser.push(b"data: {\"paused\"").unwrap().is_empty());
        assert_eq!(
            parser
                .push(b":false}\r\n\r\ndata: {\"paused\":true}\n\n")
                .unwrap(),
            vec![r#"{"paused":false}"#, r#"{"paused":true}"#]
        );
        // Multi-line data event.
        assert_eq!(
            parser.push(b"data: line1\ndata:line2\n\n").unwrap(),
            vec!["line1\nline2"]
        );
        // Oversized line fails closed.
        let mut bounded = SseParser::default();
        let big = vec![b'a'; MAX_SSE_BYTES + 1];
        assert!(bounded.push(&big).is_err());
    }
}
