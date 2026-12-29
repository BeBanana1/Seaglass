//! Translation of mpv's JSON messages into typed events.

use serde_json::Value;

use super::device::{self, AudioDevice};
use super::exclusive;
use crate::engine::AudioParams;

/// Observed properties (`observe_property`), in the order of the identifiers 1..=N.
pub const OBSERVED: [&str; 11] = [
    "playlist-pos",
    "time-pos",
    "duration",
    "pause",
    "paused-for-cache",
    "audio-params",
    "current-ao",
    "idle-active",
    "audio-device-list",
    "audio-out-params",
    "demuxer-cache-time",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Property {
    PlaylistPos(Option<i64>),
    TimePos(Option<f64>),
    Duration(Option<f64>),
    Pause(bool),
    PausedForCache(bool),
    AudioParams(Option<AudioParams>),
    CurrentAo(Option<String>),
    IdleActive(bool),
    /// WASAPI devices known to mpv, notified again when one is plugged in (gitea#79).
    AudioDeviceList(Vec<AudioDevice>),
    /// Format actually written to the output (gitea#245): Windows' mix format in shared mode,
    /// the one opened on the device in exclusive mode.
    AudioOutParams(Option<AudioParams>),
    /// Position up to which the demuxer has already read the current file (gitea#453), in
    /// seconds; a plain number, rather than the whole `demuxer-cache-state` object.
    DemuxerCacheTime(Option<f64>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Eof,
    Stop,
    Quit,
    Error,
    Redirect,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MpvEvent {
    Property(Property),
    StartFile(Option<i64>),
    FileLoaded,
    EndFile {
        reason: EndReason,
        error: Option<String>,
    },
    /// mpv may have rebuilt its filters from the file's `af` option (#364): after a seek or a
    /// loop (`playback-restart`), or with the output opened again (`audio-reconfig`).
    FiltersRebuilt,
    /// CoreAudio did not reserve the device (#371): see `exclusive::refused`.
    ExclusiveRefused,
    /// The IPC pipe closed (mpv stopped or crashed).
    Disconnected,
}

pub fn parse(msg: &Value) -> Option<MpvEvent> {
    match msg.get("event")?.as_str()? {
        "property-change" => parse_property(msg).map(MpvEvent::Property),
        "start-file" => Some(MpvEvent::StartFile(
            msg.get("playlist_entry_id").and_then(Value::as_i64),
        )),
        "file-loaded" => Some(MpvEvent::FileLoaded),
        "playback-restart" | "audio-reconfig" => Some(MpvEvent::FiltersRebuilt),
        "log-message" => exclusive::refused(msg).then_some(MpvEvent::ExclusiveRefused),
        "end-file" => Some(MpvEvent::EndFile {
            reason: match msg.get("reason").and_then(Value::as_str) {
                Some("eof") => EndReason::Eof,
                Some("stop") => EndReason::Stop,
                Some("quit") => EndReason::Quit,
                Some("error") => EndReason::Error,
                Some("redirect") => EndReason::Redirect,
                _ => EndReason::Unknown,
            },
            error: msg
                .get("file_error")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }),
        _ => None,
    }
}

fn parse_property(msg: &Value) -> Option<Property> {
    let data = msg.get("data").unwrap_or(&Value::Null);
    let flag = || data.as_bool().unwrap_or(false);
    Some(match msg.get("name")?.as_str()? {
        "playlist-pos" => Property::PlaylistPos(data.as_i64().filter(|p| *p >= 0)),
        "time-pos" => Property::TimePos(data.as_f64()),
        "duration" => Property::Duration(data.as_f64()),
        "pause" => Property::Pause(flag()),
        "paused-for-cache" => Property::PausedForCache(flag()),
        "audio-params" => Property::AudioParams(serde_json::from_value(data.clone()).ok()),
        "current-ao" => Property::CurrentAo(data.as_str().map(str::to_owned)),
        "idle-active" => Property::IdleActive(flag()),
        "audio-device-list" => Property::AudioDeviceList(device::parse_list(data)),
        "audio-out-params" => Property::AudioOutParams(serde_json::from_value(data.clone()).ok()),
        "demuxer-cache-time" => Property::DemuxerCacheTime(data.as_f64()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn property_changes() {
        let ev = parse(&json!({"event":"property-change","id":2,"name":"time-pos","data":12.5}));
        assert_eq!(ev, Some(MpvEvent::Property(Property::TimePos(Some(12.5)))));

        let ev = parse(&json!({"event":"property-change","id":2,"name":"time-pos"}));
        assert_eq!(ev, Some(MpvEvent::Property(Property::TimePos(None))));

        let ev = parse(&json!({"event":"property-change","id":1,"name":"playlist-pos","data":-1}));
        assert_eq!(ev, Some(MpvEvent::Property(Property::PlaylistPos(None))));

        let ev = parse(
            &json!({"event":"property-change","id":11,"name":"demuxer-cache-time","data":95.2}),
        );
        assert_eq!(
            ev,
            Some(MpvEvent::Property(Property::DemuxerCacheTime(Some(95.2))))
        );
    }

    #[test]
    fn filters_may_have_been_rebuilt() {
        for event in ["playback-restart", "audio-reconfig"] {
            assert_eq!(
                parse(&json!({ "event": event })),
                Some(MpvEvent::FiltersRebuilt),
                "{event}"
            );
        }
        assert_eq!(parse(&json!({"event":"seek"})), None);
    }

    #[test]
    fn audio_params() {
        let ev = parse(
            &json!({"event":"property-change","name":"audio-params","data":{
                "format":"s32","samplerate":96000,"channels":"stereo","hr-channels":"stereo","channel-count":2
            }}),
        );
        let expected = AudioParams {
            format: "s32".into(),
            samplerate: 96000,
            channel_count: 2,
        };
        assert_eq!(
            ev,
            Some(MpvEvent::Property(Property::AudioParams(Some(expected))))
        );

        // End of file: mpv sends the property without `data`.
        let ev = parse(&json!({"event":"property-change","id":6,"name":"audio-params"}));
        assert_eq!(ev, Some(MpvEvent::Property(Property::AudioParams(None))));
    }

    #[test]
    fn end_file_error() {
        let ev = parse(
            &json!({"event":"end-file","reason":"error","playlist_entry_id":1,"file_error":"loading failed"}),
        );
        assert_eq!(
            ev,
            Some(MpvEvent::EndFile {
                reason: EndReason::Error,
                error: Some("loading failed".into())
            })
        );
    }

    #[test]
    fn start_file_carries_entry_id() {
        assert_eq!(
            parse(&json!({"event":"start-file","playlist_entry_id":7})),
            Some(MpvEvent::StartFile(Some(7)))
        );
        assert_eq!(
            parse(&json!({"event":"start-file"})),
            Some(MpvEvent::StartFile(None))
        );
    }

    /// Messages read from mpv 0.42.0 on macOS 15, the device being held by another app (#371).
    #[test]
    fn a_device_coreaudio_did_not_reserve() {
        let log = |prefix: &str, text: &str| {
            parse(&json!({"event":"log-message","prefix":prefix,"level":"warn","text":text}))
        };
        let ao = "ao/coreaudio_exclusive";
        assert_eq!(
            log(ao, "failed to set hogmode (goh[33]/560492391)\n"),
            Some(MpvEvent::ExclusiveRefused)
        );
        // It says more about it, once is enough.
        assert_eq!(
            log(ao, "error changing physical format (goh[33]/560492391)\n"),
            None
        );
        assert_eq!(log("cplayer", "failed to set hogmode\n"), None);
    }

    #[test]
    fn replies_are_not_events() {
        assert_eq!(parse(&json!({"request_id":3,"error":"success"})), None);
    }
}
