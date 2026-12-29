//! Exclusive mode (WASAPI gitea#245, CoreAudio #371): mpv opens the device for itself alone,
//! bypassing the system's mixer. Pure logic here; the actor decides when to turn it on.

use serde_json::Value;

/// Value of `--audio-exclusive` / `audio-exclusive`.
pub fn arg(exclusive: bool) -> String {
    format!("--audio-exclusive={}", if exclusive { "yes" } else { "no" })
}

/// `current-ao` as shown in the signal path, which gives the mode apart: on CoreAudio, exclusive
/// mode is an output of its own (#371).
pub fn driver(ao: String) -> String {
    match ao.as_str() {
        "coreaudio_exclusive" => "coreaudio".into(),
        _ => ao,
    }
}

/// True for the `log-message` by which mpv says that CoreAudio did not reserve the device (#371),
/// held by another app for example. Only a warning for mpv (`ao_coreaudio_exclusive.c`): it plays
/// on, without any sound, and no event says so. `scripts/macos-smoke.sh` checks the words.
pub fn refused(msg: &Value) -> bool {
    let text = |key| msg.get(key).and_then(Value::as_str).unwrap_or_default();
    text("prefix") == "ao/coreaudio_exclusive" && text("text").starts_with("failed to set hogmode")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_flag() {
        assert_eq!(arg(true), "--audio-exclusive=yes");
        assert_eq!(arg(false), "--audio-exclusive=no");
    }

    /// Real mpv on the real WASAPI output, sine at −40 dBFS and volume 30:
    /// - in shared mode, `audio-out-params` is Windows' mix format;
    /// - `audio-exclusive` changes live, without interrupting the track;
    /// - in exclusive mode, `audio-out-params` gives the format actually opened;
    /// - another player in exclusive mode on the same device fails;
    /// - device held by another player: switching to exclusive, then loading a track, both
    ///   end in `end-file` `error` [`INIT_FAILED`].
    ///
    /// `cargo test live_exclusive -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv on the audio output, in exclusive mode"]
    #[cfg(windows)]
    async fn live_exclusive() {
        use std::time::Duration;

        use serde_json::{Value, json};

        use crate::mpv::CacheSize;
        use crate::mpv::device::INIT_FAILED;
        use crate::mpv::events::{EndReason, MpvEvent, Property};
        use crate::player::normalize::tests::quiet_wav;

        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("mpv/seaglass.conf");
        let pipe = crate::mpv::process::new_pipe_name();
        let mut mpv =
            crate::mpv::process::spawn(&conf, CacheSize::Mib32, None, false, &pipe).unwrap();
        let (events_tx, mut events) = tokio::sync::mpsc::channel(256);
        let handle = crate::mpv::ipc::connect(events_tx, &pipe, || false)
            .await
            .unwrap();
        let cmd = |c: Vec<Value>| {
            let handle = handle.clone();
            async move { handle.command(c).await }
        };
        async fn out_params(
            events: &mut tokio::sync::mpsc::Receiver<MpvEvent>,
        ) -> crate::engine::AudioParams {
            tokio::time::timeout(Duration::from_secs(10), async {
                while let Some(ev) = events.recv().await {
                    if let MpvEvent::Property(Property::AudioOutParams(Some(p))) = ev {
                        return p;
                    }
                }
                panic!("mpv closed");
            })
            .await
            .expect("audio-out-params expected")
        }
        let pos = |v: Value| v.as_f64().unwrap_or(0.0);

        let wav = quiet_wav("exclusive", 8, 440.0);
        cmd(vec![json!("set_property"), json!("volume"), json!(30)])
            .await
            .unwrap();
        cmd(vec![json!("loadfile"), json!(wav.to_string_lossy())])
            .await
            .unwrap();
        let shared = out_params(&mut events).await;
        println!("shared: {shared:?}");

        tokio::time::sleep(Duration::from_millis(1000)).await;
        let before = pos(cmd(vec![json!("get_property"), json!("time-pos")])
            .await
            .unwrap());
        cmd(vec![
            json!("set_property"),
            json!("audio-exclusive"),
            json!(true),
        ])
        .await
        .unwrap();
        let exclusive = out_params(&mut events).await;
        println!("exclusive: {exclusive:?}");
        tokio::time::sleep(Duration::from_millis(1000)).await;
        let after = pos(cmd(vec![json!("get_property"), json!("time-pos")])
            .await
            .unwrap());
        println!("position before the switch {before:.2} s, after {after:.2} s");
        assert!(after > before + 0.5, "{before} → {after}");

        // Another player claims the same device in exclusive mode.
        let other = std::process::Command::new(
            std::env::var_os("SEAGLASS_MPV_PATH").unwrap_or_else(|| "mpv".into()),
        )
        .args([
            "--no-config",
            "--no-video",
            "--ao=wasapi",
            "--audio-exclusive=yes",
            "--volume=0",
            "--msg-level=all=error",
        ])
        .arg(wav.to_string_lossy().as_ref())
        .output()
        .unwrap();
        println!("other player: {}", other.status);
        assert!(
            !other.status.success(),
            "the device was taken in exclusive mode"
        );

        cmd(vec![
            json!("set_property"),
            json!("audio-exclusive"),
            json!(false),
        ])
        .await
        .unwrap();
        println!("back to shared: {:?}", out_params(&mut events).await);

        // The other player holds the device in exclusive mode: switching to exclusive in turn,
        // our mpv sees the current track fail, then a new track too.
        let mut holder = std::process::Command::new(
            std::env::var_os("SEAGLASS_MPV_PATH").unwrap_or_else(|| "mpv".into()),
        )
        .args([
            "--no-config",
            "--no-video",
            "--ao=wasapi",
            "--audio-exclusive=yes",
            "--volume=0",
            "--loop-file=inf",
        ])
        .arg(wav.to_string_lossy().as_ref())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        while events.try_recv().is_ok() {}
        async fn end_file(events: &mut tokio::sync::mpsc::Receiver<MpvEvent>) -> Vec<MpvEvent> {
            let mut seen = Vec::new();
            let _ = tokio::time::timeout(Duration::from_secs(4), async {
                while let Some(ev) = events.recv().await {
                    let done = matches!(ev, MpvEvent::EndFile { .. });
                    seen.push(ev);
                    if done {
                        break;
                    }
                }
            })
            .await;
            seen
        }
        cmd(vec![
            json!("set_property"),
            json!("audio-exclusive"),
            json!(true),
        ])
        .await
        .unwrap();
        let failed = MpvEvent::EndFile {
            reason: EndReason::Error,
            error: Some(INIT_FAILED.into()),
        };
        let seen = end_file(&mut events).await;
        println!("switch, device taken: {seen:?}");
        assert_eq!(seen.last(), Some(&failed));
        cmd(vec![json!("loadfile"), json!(wav.to_string_lossy())])
            .await
            .unwrap();
        let seen = end_file(&mut events).await;
        println!("new track, device taken: {seen:?}");
        assert_eq!(seen.last(), Some(&failed));
        let _ = holder.kill();
        let _ = holder.wait();

        let _ = mpv.child.start_kill();
        let _ = std::fs::remove_file(&wav);
    }

    /// Real mpv on the first CoreAudio output, or the one of `SEAGLASS_TEST_DEVICE`, which has to
    /// accept 44.1 kHz (#371):
    /// - in exclusive mode, the device takes the rate of the track;
    /// - turning it off goes on with the track;
    /// - held by another player, the device is not reserved, and mpv says so.
    ///
    /// `cargo test live_exclusive -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv on the audio output, in exclusive mode"]
    #[cfg(target_os = "macos")]
    async fn live_exclusive() {
        use std::sync::Arc;
        use std::time::Duration;

        use tokio::sync::mpsc;

        use crate::engine::{Engine, Event, Filters, Op};
        use crate::mpv::CacheSize;
        use crate::mpv::engine::{MpvEngine, Output};
        use crate::mpv::process::ProcessGuard;
        use crate::player::normalize::tests::quiet_wav;

        async fn wait<T>(
            events: &mut mpsc::Receiver<Event>,
            what: &str,
            pick: impl Fn(&Event) -> Option<T>,
        ) -> T {
            tokio::time::timeout(Duration::from_secs(10), async {
                while let Some(ev) = events.recv().await {
                    if let Some(found) = pick(&ev) {
                        return found;
                    }
                }
                panic!("mpv closed before: {what}")
            })
            .await
            .unwrap_or_else(|_| panic!("timed out: {what}"))
        }
        let format = |ev: &Event| match ev {
            Event::DeviceFormat(Some(p)) => Some((p.format.clone(), p.samplerate)),
            _ => None,
        };
        let after = |min: f64| {
            move |ev: &Event| match ev {
                Event::Position(Some(p)) if *p > min => Some(*p),
                _ => None,
            }
        };

        let conf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("mpv/seaglass.conf");
        let guard = Arc::new(ProcessGuard::default());
        let (tx, mut events) = mpsc::channel(256);
        let engine = MpvEngine::start(&conf, CacheSize::Mib32, Output::default(), &guard, tx)
            .await
            .unwrap();
        let named = std::env::var("SEAGLASS_TEST_DEVICE").ok();
        let device = wait(&mut events, "device list", |ev| match ev {
            Event::Devices(list) => match &named {
                Some(id) => list.iter().find(|d| d.id == *id).cloned(),
                None => list.first().cloned(),
            },
            _ => None,
        })
        .await;
        println!("device: {device:?}");
        let wav = quiet_wav("exclusive", 20, 440.0);
        let play = || Op::Play {
            url: wav.to_string_lossy().into_owned(),
            start: 0.0,
            filters: Filters::default(),
        };

        // As the player does: the device first.
        engine
            .apply(Op::OutputDevice(device.id.clone()))
            .await
            .unwrap();
        engine.apply(Op::Exclusive(true)).await.unwrap();
        engine.apply(play()).await.unwrap();
        let exclusive = wait(&mut events, "exclusive output", format).await;
        println!("exclusive: {exclusive:?}");
        if named.is_some() {
            assert_eq!(exclusive.1, 44_100, "the rate of the track");
        }
        wait(&mut events, "exclusive playback", after(1.0)).await;
        engine.apply(Op::Exclusive(false)).await.unwrap();
        println!(
            "shared: {:?}",
            wait(&mut events, "shared output", format).await
        );
        wait(&mut events, "shared playback", after(2.0)).await;

        // Another player holds the device: ours turns the mode on, then plays a new track.
        let other_guard = Arc::new(ProcessGuard::default());
        let (tx, mut other_events) = mpsc::channel(256);
        let output = Output {
            device: Some(&device.id),
            exclusive: true,
        };
        let other = MpvEngine::start(&conf, CacheSize::Mib32, output, &other_guard, tx)
            .await
            .unwrap();
        other.apply(play()).await.unwrap();
        wait(&mut other_events, "the other player", after(0.5)).await;
        let refused = |ev: &Event| (*ev == Event::ExclusiveRefused).then_some(());
        engine.apply(Op::Exclusive(true)).await.unwrap();
        wait(&mut events, "refused when turned on", refused).await;
        engine.apply(Op::Stop).await.unwrap();
        engine.apply(play()).await.unwrap();
        wait(&mut events, "refused on a new track", refused).await;

        // Given back: ours has it again.
        engine.apply(Op::Stop).await.unwrap();
        other_guard.terminate();
        tokio::time::sleep(Duration::from_millis(500)).await;
        while events.try_recv().is_ok() {}
        engine.apply(play()).await.unwrap();
        let mut heard = 0.0;
        while heard < 1.0 {
            heard = wait(&mut events, "playback once given back", |ev| match ev {
                Event::ExclusiveRefused => panic!("still held"),
                Event::Position(Some(p)) => Some(*p),
                _ => None,
            })
            .await;
        }
        guard.terminate();
        let _ = std::fs::remove_file(&wav);
    }
}
