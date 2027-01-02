//! Exclusive mode (WASAPI gitea#245, CoreAudio #371): the engine opens the device for itself
//! alone. Normalization is suspended (no filter set); the software volume stays available,
//! and the signal path then says the signal is no longer bit-perfect.

use serde::Serialize;

use super::actor::Player;
use crate::engine::Op;
use crate::i18n::{tr, trf};
use crate::mpv::device::AUTO;

/// Outputs the engine can open in exclusive mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub enum ExclusiveSupport {
    /// None: Media3 has no usable exclusive mode, and on Linux (gitea#17) neither PipeWire nor
    /// PulseAudio offers it through mpv (direct ALSA on `hw:` is still to be studied).
    Unavailable,
    /// Any, the system's default one included (Windows).
    AnyDevice,
    /// One chosen in Settings only (macOS, #371): as soon as a device is reserved, macOS makes
    /// another one its default, where mpv would go on at the next change of format.
    ChosenDevice,
}

impl ExclusiveSupport {
    pub fn here() -> Self {
        if cfg!(windows) {
            Self::AnyDevice
        } else if cfg!(target_os = "macos") {
            Self::ChosenDevice
        } else {
            Self::Unavailable
        }
    }

    /// `device`: value of mpv's `audio-device`.
    pub(super) fn allows(self, device: &str) -> bool {
        match self {
            Self::Unavailable => false,
            Self::AnyDevice => true,
            Self::ChosenDevice => device != AUTO,
        }
    }
}

impl Player {
    /// Setting changed. The caller (`set_sound`) then removes normalization from the current
    /// track, or puts it back.
    pub(super) async fn set_exclusive(&mut self, wanted: bool) {
        self.exclusive_wanted = wanted;
        let on = wanted && self.exclusive_support.allows(self.output.applied());
        self.apply_exclusive(on).await;
    }

    /// For an output about to be opened: what its device's profile says, if it has one
    /// (`sync_device_profile` then applies the rest), else the setting.
    pub(super) fn exclusive_next(&self) -> bool {
        let device = self.output.in_use();
        let wanted = self.profiles.exclusive_of(device.as_deref());
        wanted.unwrap_or(self.exclusive_wanted)
            && self.exclusive_support.allows(self.output.applied())
    }

    /// Applied live: mpv reopens the output, a tiny gap is normal.
    pub(super) async fn apply_exclusive(&mut self, on: bool) {
        if on == self.state.exclusive {
            return;
        }
        tracing::info!("exclusive mode: {on}");
        self.state.exclusive = on;
        self.normalizer.bypass = on;
        self.engine_op(Op::Exclusive(on)).await;
    }

    /// The output does not open in exclusive mode (device already taken by another app, or
    /// format refused): playback stops, paused on the track, with a clear message. No
    /// silent switch to shared mode: Play tries again at the same position.
    pub(super) async fn on_exclusive_failed(&mut self) {
        tracing::warn!("cannot open the output in exclusive mode");
        self.engine_op(Op::Stop).await;
        self.log_close();
        self.loaded = false;
        self.opening = super::actor::Opening::Idle;
        self.next.forget();
        self.preloading = false;
        self.state.loading = false;
        self.note_buffering(false);
        self.pending_start = None;
        self.load_req += 1;
        self.preload_req += 1;
        if let Some(h) = self.resolve_task.take() {
            h.abort();
        }
        if let Some(h) = self.preload_task.take() {
            h.abort();
        }
        self.state.paused = true;
        let message = match self.output.describe().name {
            // Some DACs refuse 24 bits in mpv's exclusive mode there (mpv#4478, #371).
            Some(name) if cfg!(target_os = "macos") => trf!(
                "Impossible d'ouvrir « {name} » en mode exclusif : une autre application l'utilise peut-être, ou il refuse le format de ce titre",
                "Cannot open “{name}” in exclusive mode: another application may be using it, or it refuses the format of this track"
            ),
            Some(name) => trf!(
                "Impossible d'ouvrir « {name} » en mode exclusif : une autre application l'utilise peut-être",
                "Cannot open “{name}” in exclusive mode: another application may be using it"
            ),
            None => tr(
                "Impossible d'ouvrir la sortie audio en mode exclusif : une autre application l'utilise peut-être",
                "Cannot open the audio output in exclusive mode: another application may be using it",
            )
            .into(),
        };
        self.toast("error", message);
    }
}
