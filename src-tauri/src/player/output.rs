//! Audio output device (gitea#79): saved choice, mpv's list, and fallback to the system
//! default device when the choice is unplugged, without losing that choice.

use serde::Serialize;

use super::actor::Player;
use crate::engine::Op;
use crate::i18n::trf;
use crate::mpv::device::{self, AUTO, AudioDevice};

/// List sent to Settings (`audio_devices`, `audio-devices` event).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct AudioDevices {
    /// WASAPI devices known to mpv.
    pub devices: Vec<AudioDevice>,
    /// Identifier of the Windows default device, if known.
    pub system_default: Option<String>,
}

/// Output actually in use, for the signal path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct OutputDevice {
    /// Windows name of the device opened by mpv; `None` if unknown.
    pub name: Option<String>,
    /// Output on the system default device (no choice, or fallback).
    pub system_default: bool,
    /// Chosen device that is unavailable (unplugged, refused): its saved name.
    pub missing: Option<String>,
}

/// Output state, held by the actor. Pure logic: the engine operations are sent by the
/// `Player` methods below.
#[derive(Debug, Clone)]
pub(super) struct Output {
    chosen: Option<AudioDevice>,
    /// `None` until mpv sent its first list.
    list: Option<Vec<AudioDevice>>,
    system_default: Option<String>,
    /// Listed device that refused to open, forgotten at the next list.
    unusable: Option<String>,
    /// Current value of `audio-device` in mpv (also passed on the command line).
    applied: String,
    fallback: bool,
}

impl Output {
    pub(super) fn new(chosen: Option<AudioDevice>) -> Self {
        let applied = chosen
            .as_ref()
            .map_or_else(|| AUTO.to_owned(), |d| d.id.clone());
        Self {
            chosen,
            list: None,
            system_default: None,
            unusable: None,
            applied,
            fallback: false,
        }
    }

    /// Value of `--audio-device` when mpv is launched.
    pub(super) fn launch_device(&self) -> Option<&str> {
        self.chosen.as_ref().map(|d| d.id.as_str())
    }

    /// Device to pass on recovery restart: respects an active fallback so mpv does not
    /// re-open a broken/unplugged device.
    pub(super) fn effective_launch_device(&self) -> Option<&str> {
        if self.fallback || self.applied == AUTO {
            None
        } else {
            Some(self.applied.as_str())
        }
    }

    /// Current value of `audio-device`.
    pub(super) fn applied(&self) -> &str {
        &self.applied
    }

    pub(super) fn devices(&self) -> AudioDevices {
        AudioDevices {
            devices: self.list.clone().unwrap_or_default(),
            system_default: self.system_default.clone(),
        }
    }

    /// Identifier of the device in use: the choice, or in `auto` the system's
    /// (unknown on Linux).
    pub(super) fn in_use(&self) -> Option<String> {
        if self.applied == AUTO {
            self.system_default.clone()
        } else {
            Some(self.applied.clone())
        }
    }

    /// New list from mpv. Returns the name of the device used until now (the choice, or the
    /// system's in `auto`) if it just disappeared from it: unplugged (gitea#348).
    /// A change of the default device whose old one stays listed does not count.
    fn set_list(
        &mut self,
        list: Vec<AudioDevice>,
        system_default: Option<String>,
    ) -> Option<String> {
        let lost = self
            .in_use()
            .and_then(|id| device::find(self.list.as_deref()?, &id))
            .filter(|d| device::find(&list, &d.id).is_none())
            .map(|d| d.name.clone());
        self.list = Some(list);
        self.system_default = system_default;
        self.unusable = None;
        lost
    }

    /// Another default device, with the same list (#547). Returns `false` if it is the one already
    /// known. Unlike a new list, it says nothing of a device that refused to open.
    fn set_system_default(&mut self, system_default: Option<String>) -> bool {
        let changed = self.system_default != system_default;
        self.system_default = system_default;
        changed
    }

    /// Recomputes the device to ask for. Returns the new value of `audio-device` if it
    /// changes, and the switch to fallback (`Some(true)`) or its end (`Some(false)`).
    fn update(&mut self) -> (Option<String>, Option<bool>) {
        let resolved = device::resolve(
            self.chosen.as_ref(),
            self.list.as_deref(),
            self.unusable.as_deref(),
        );
        let changed = (resolved.device != self.applied).then(|| resolved.device.clone());
        self.applied = resolved.device;
        let transition = (resolved.fallback != self.fallback).then_some(resolved.fallback);
        self.fallback = resolved.fallback;
        (changed, transition)
    }

    pub(super) fn describe(&self) -> OutputDevice {
        let list = self.list.as_deref().unwrap_or(&[]);
        let auto = self.applied == AUTO;
        let id = if auto {
            self.system_default.as_deref()
        } else {
            Some(self.applied.as_str())
        };
        let name = id
            .and_then(|id| device::find(list, id))
            .map(|d| d.name.clone())
            .or_else(|| {
                // Choice not confirmed by the list yet: saved name.
                (!auto)
                    .then(|| self.chosen.as_ref().map(|d| d.name.clone()))
                    .flatten()
            });
        OutputDevice {
            name,
            system_default: auto,
            missing: self
                .fallback
                .then(|| self.chosen.as_ref().map(|d| d.name.clone()))
                .flatten(),
        }
    }

    fn chosen_name(&self) -> String {
        self.chosen
            .as_ref()
            .map(|d| d.name.clone())
            .unwrap_or_default()
    }
}

async fn system_default() -> Option<String> {
    tokio::task::spawn_blocking(device::system_default_id)
        .await
        .ok()
        .flatten()
}

impl Player {
    /// New list from mpv (startup, plugging).
    pub(super) async fn on_device_list(&mut self, list: Vec<AudioDevice>) {
        let lost = self.output.set_list(list, system_default().await);
        self.emit_devices();
        // Unplugged during playback (gitea#348), or just before it (#455): pause before
        // switching the output, so that nothing comes out of the speakers; this toast replaces
        // the fallback one.
        match lost {
            Some(name) if self.pause_on_unplug && self.will_play() => {
                self.set_paused(true).await;
                self.apply_output_device(false).await;
                self.toast(
                    "info",
                    trf!(
                        "« {name} » débranché : lecture en pause",
                        "“{name}” unplugged: playback paused"
                    ),
                );
            }
            _ => self.apply_output_device(true).await,
        }
    }

    /// The system has another default device: its name in the signal path, and its own settings if
    /// it is the one in use (#547).
    pub(super) async fn on_default_device(&mut self) {
        if self.output.set_system_default(system_default().await) {
            // Before mpv's first list, an empty one would be shown as "no device".
            if self.output.list.is_some() {
                self.emit_devices();
            }
            self.apply_output_device(false).await;
        }
    }

    fn emit_devices(&self) {
        if let Err(e) = self.outlet.emit("audio-devices", self.output.devices()) {
            tracing::warn!("cannot emit audio-devices: {e}");
        }
    }

    /// Choice made in Settings, applied live (mpv reopens the output without
    /// interrupting the track).
    pub(super) async fn set_audio_device(&mut self, chosen: Option<AudioDevice>) {
        if chosen == self.output.chosen {
            return;
        }
        self.output.chosen = chosen;
        self.output.unusable = None;
        self.apply_output_device(false).await;
    }

    /// The engine could not open the output: if it is the chosen device, fall back to
    /// the system's and resume the track at the same position. Returns `true` if the error
    /// is handled here (the URL retry is not used up).
    pub(super) async fn on_output_init_failed(&mut self) -> bool {
        if self.output.applied == AUTO {
            return false;
        }
        self.output.unusable = Some(self.output.applied.clone());
        self.apply_output_device(true).await;
        if let Some(id) = self.queue.current() {
            self.load_current(id, self.state.time_pos);
        }
        true
    }

    /// Sets `audio-device` if it changes and updates the signal path. `announce`: toast
    /// on switching to fallback and on coming back to the chosen device (not for a choice
    /// made in Settings).
    async fn apply_output_device(&mut self, announce: bool) {
        let normalized = self.normalizer.effective();
        let (changed, transition) = self.output.update();
        if let Some(value) = changed {
            tracing::info!("audio output: {value}");
            // Exclusive mode may not be possible on both outputs, or not wanted on the new one by
            // its profile (#371): that one is then never opened with it, not even between the two
            // operations.
            let exclusive = self.exclusive_next();
            if !exclusive {
                self.apply_exclusive(false).await;
            }
            self.engine_op(Op::OutputDevice(value)).await;
            if exclusive {
                self.apply_exclusive(true).await;
            }
        }
        if announce && let Some(fallback) = transition {
            let name = self.output.chosen_name();
            let message = if fallback {
                trf!(
                    "« {name} » indisponible : sortie sur le périphérique par défaut",
                    "“{name}” unavailable: playing on the default device"
                )
            } else {
                trf!(
                    "Sortie de nouveau sur « {name} »",
                    "Playing on “{name}” again"
                )
            };
            self.toast("info", message);
        }
        self.state.output_device = Some(self.output.describe());
        self.sync_device_profile(normalized).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAC: &str = "wasapi/{dac}";
    const SPEAKERS: &str = "wasapi/{speakers}";

    fn dev(id: &str, name: &str) -> AudioDevice {
        AudioDevice {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn unplug_and_replug_keep_the_choice() {
        let mut out = Output::new(Some(dev(DAC, "DAC")));
        assert_eq!(out.launch_device(), Some(DAC));
        assert_eq!(out.describe().name.as_deref(), Some("DAC"));

        out.list = Some(vec![dev(SPEAKERS, "Haut-parleurs"), dev(DAC, "DAC USB")]);
        out.system_default = Some(SPEAKERS.into());
        assert_eq!(out.update(), (None, None));
        assert_eq!(
            out.describe(),
            OutputDevice {
                name: Some("DAC USB".into()),
                system_default: false,
                missing: None
            }
        );

        // Unplugged: system default, choice kept.
        out.list = Some(vec![dev(SPEAKERS, "Haut-parleurs")]);
        assert_eq!(out.update(), (Some(AUTO.into()), Some(true)));
        assert_eq!(
            out.describe(),
            OutputDevice {
                name: Some("Haut-parleurs".into()),
                system_default: true,
                missing: Some("DAC".into())
            }
        );
        assert_eq!(
            out.update(),
            (None, None),
            "nothing changes without a new list"
        );

        // Plugged back.
        out.list = Some(vec![dev(SPEAKERS, "Haut-parleurs"), dev(DAC, "DAC USB")]);
        assert_eq!(out.update(), (Some(DAC.into()), Some(false)));
        assert_eq!(out.describe().missing, None);
    }

    #[test]
    fn unplugging_the_device_in_use_is_reported() {
        let speakers = || dev(SPEAKERS, "Haut-parleurs");
        let dac = || dev(DAC, "DAC USB");
        let both = || vec![speakers(), dac()];

        // Chosen device: the first list reports nothing, even when it is missing from it.
        let mut out = Output::new(Some(dev(DAC, "DAC")));
        assert_eq!(out.set_list(vec![speakers()], Some(SPEAKERS.into())), None);
        out.update();
        assert_eq!(out.set_list(both(), Some(SPEAKERS.into())), None);
        out.update();
        // Another device disappears: nothing.
        assert_eq!(out.set_list(vec![dac()], None), None);
        out.update();
        // The device in use disappears.
        assert_eq!(
            out.set_list(vec![speakers()], Some(SPEAKERS.into())),
            Some("DAC USB".into())
        );
        out.update();
        // Already in fallback: the next list does not report it a second time.
        assert_eq!(out.set_list(vec![speakers()], Some(SPEAKERS.into())), None);

        // System default device.
        let mut out = Output::new(None);
        assert_eq!(out.set_list(both(), Some(DAC.into())), None);
        out.update();
        // Default changed in Windows, the old one still plugged in: nothing.
        assert_eq!(out.set_list(both(), Some(SPEAKERS.into())), None);
        out.update();
        assert_eq!(out.set_list(both(), Some(DAC.into())), None);
        out.update();
        // Default headset unplugged: Windows moves to the speakers.
        assert_eq!(
            out.set_list(vec![speakers()], Some(SPEAKERS.into())),
            Some("DAC USB".into())
        );
        // Unknown default (Linux): nothing to report.
        let mut out = Output::new(None);
        assert_eq!(out.set_list(both(), None), None);
        assert_eq!(out.set_list(vec![speakers()], None), None);
    }

    /// Another default device chosen in the system, the same ones listed (#547).
    #[test]
    fn default_device_changes_without_a_new_list() {
        let both = || vec![dev(SPEAKERS, "Haut-parleurs"), dev(DAC, "DAC USB")];
        let mut out = Output::new(None);
        out.set_list(both(), Some(DAC.into()));
        assert!(!out.set_system_default(Some(DAC.into())), "already known");
        assert!(out.set_system_default(Some(SPEAKERS.into())));
        assert_eq!(out.update(), (None, None), "mpv follows it on its own");
        assert_eq!(out.describe().name.as_deref(), Some("Haut-parleurs"));
        // The DAC is not the one in use anymore: unplugging it pauses nothing.
        let speakers = vec![dev(SPEAKERS, "Haut-parleurs")];
        assert_eq!(out.set_list(speakers, Some(SPEAKERS.into())), None);

        // A chosen device that refused to open is not tried again for that.
        let mut out = Output::new(Some(dev(DAC, "DAC")));
        out.set_list(both(), Some(SPEAKERS.into()));
        out.unusable = Some(DAC.into());
        assert_eq!(out.update(), (Some(AUTO.into()), Some(true)));
        assert!(out.set_system_default(Some(DAC.into())));
        assert_eq!(out.update(), (None, None));
    }

    #[test]
    fn refused_device_falls_back() {
        let mut out = Output::new(Some(dev(DAC, "DAC")));
        out.list = Some(vec![dev(DAC, "DAC")]);
        out.update();
        out.unusable = Some(DAC.into());
        assert_eq!(out.update(), (Some(AUTO.into()), Some(true)));
        // Without a known default device, the name stays unknown.
        assert_eq!(out.describe().name, None);
        assert!(out.describe().system_default);
    }

    #[test]
    fn system_default_choice() {
        let mut out = Output::new(None);
        assert_eq!(out.launch_device(), None);
        out.list = Some(vec![dev(SPEAKERS, "Haut-parleurs")]);
        out.system_default = Some(SPEAKERS.into());
        assert_eq!(out.update(), (None, None));
        assert_eq!(
            out.describe(),
            OutputDevice {
                name: Some("Haut-parleurs".into()),
                system_default: true,
                missing: None
            }
        );
        // Choose a device, then go back to the default.
        out.chosen = Some(dev(SPEAKERS, "Haut-parleurs"));
        assert_eq!(out.update(), (Some(SPEAKERS.into()), None));
        out.chosen = None;
        assert_eq!(out.update(), (Some(AUTO.into()), None));
    }

    #[test]
    fn recovery_uses_fallback_device_after_unplug() {
        let mut out = Output::new(Some(dev(DAC, "DAC")));
        assert_eq!(out.effective_launch_device(), Some(DAC));
        out.list = Some(vec![dev(SPEAKERS, "Speakers")]);
        assert_eq!(out.update(), (Some(AUTO.into()), Some(true)));
        assert_eq!(out.effective_launch_device(), None);
        out.list = Some(vec![dev(SPEAKERS, "Speakers"), dev(DAC, "DAC")]);
        assert_eq!(out.update(), (Some(DAC.into()), Some(false)));
        assert_eq!(out.effective_launch_device(), Some(DAC));
    }
}
