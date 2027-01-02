// State shared by the Settings tabs. `Settings.svelte` creates one per mount and passes it
// to every tab: it lives exactly as long as the page, so switching tabs keeps the playback
// settings, a running update check, a pasted import or an open changelog.

import {
  commands,
  type ExclusiveSupport,
  type PlaybackSettings,
  type QualityCap,
} from "../../lib/ipc";
import { t } from "../../lib/i18n.svelte";
import { SaveQueue, type Change } from "../../lib/saveQueue";
import { pushToast } from "../../lib/stores/toasts.svelte";
import { ui } from "../../lib/stores/ui.svelte";

export type UpdateCheck = "idle" | "checking" | "uptodate" | "downloading" | "ready";

export function fail(e: unknown) {
  pushToast({ level: "error", message: String(e) });
}

export class SettingsState {
  playback = $state<PlaybackSettings | null>(null);
  autostart = $state<boolean | null>(null);
  autostartBusy = $state(false);
  discordAvailable = $state(false);
  lastfmAvailable = $state(false);
  // Global shortcuts (gitea#413): offered by the system (not on Linux without an X server).
  globalShortcutsAvailable = $state(false);
  changelogOpen = $state(false);
  /** Easter egg (gitea#399): 7 clicks in a row on the version start the end credits. */
  creditsOpen = $state(false);
  #versionClicks = 0;
  #versionTimer: ReturnType<typeof setTimeout> | undefined;
  // False on Linux outside an AppImage (gitea#314): no "Check" button.
  updatesAvailable = $state(true);
  // Built-in update folder (gitea#452); `null`: no updates, nothing to offer.
  updateServer = $state<string | null>(null);
  exclusiveSupport = $state<ExclusiveSupport>("unavailable");
  // Android 12+ (gitea#203): TIDAL links given to the app; `null` = nothing to set or not read yet.
  links = $state<{ enabled: boolean } | null>(null);
  // Android (gitea#492): quality lowered by the battery right now.
  qualityCap = $state<QualityCap | null>(null);
  updateCheck = $state<UpdateCheck>("idle");
  downloadingVersion = $state("");
  // gitea#352: settings backup through the clipboard; `null` = import field closed.
  importText = $state<string | null>(null);
  importing = $state(false);

  /** macOS (#371): exclusive mode only opens a device chosen here, not the system's default. */
  get exclusiveNeedsDevice(): boolean {
    // Not while the settings are being read: a device may be chosen.
    if (this.playback === null) return false;
    return this.exclusiveSupport === "chosenDevice" && !this.playback.audioDevice;
  }

  /** Exclusive mode (gitea#245) on, for the output chosen. On Android 14+ (`usbDac`),
   *  normalization is suspended dynamically only while a USB DAC is in bit-perfect mode,
   *  so Settings leaves the normalization controls available. */
  get exclusive(): boolean {
    if (this.exclusiveSupport === "usbDac") return false;
    return this.playback?.exclusive === true && !this.exclusiveNeedsDevice;
  }

  clickVersion = () => {
    clearTimeout(this.#versionTimer);
    this.#versionTimer = setTimeout(() => (this.#versionClicks = 0), 1500);
    if (++this.#versionClicks < 7) return;
    this.#versionClicks = 0;
    if (ui.settings.easterEggs) this.creditsOpen = true;
  };

  // One save at a time, each starting from the last one asked for (#428): two settings changed
  // close together do not undo each other. `null` until they are loaded.
  #playbackSaves: SaveQueue<PlaybackSettings> | null = null;

  loadPlayback = async () => {
    try {
      const loaded = await commands.playbackSettings();
      this.playback = loaded;
      this.#playbackSaves ??= new SaveQueue(this.#sendPlayback, () => this.playback ?? loaded);
      this.#playbackSaves.received(loaded);
    } catch (e) {
      fail(e);
    }
  };

  /** Resolves once saved, refused or not. Does nothing before the settings are loaded. */
  savePlayback = async (change: Change<PlaybackSettings>) => {
    await this.#playbackSaves?.save(change);
  };

  #sendPlayback = async (next: PlaybackSettings) => {
    try {
      await commands.setPlaybackSettings(next);
      this.playback = next;
    } catch (e) {
      fail(e);
    }
  };

  loadAutostart = async () => {
    try {
      this.autostart = await commands.autostartEnabled();
    } catch (e) {
      fail(e);
    }
  };

  toggleAutostart = async () => {
    if (this.autostart === null || this.autostartBusy) return;
    this.autostartBusy = true;
    try {
      this.autostart = await commands.setAutostart(!this.autostart);
    } catch (e) {
      fail(e);
      await this.loadAutostart();
    } finally {
      this.autostartBusy = false;
    }
  };

  checkUpdates = async () => {
    if (this.updateCheck === "checking" || this.updateCheck === "downloading") return;
    this.updateCheck = "checking";
    try {
      // A version already downloaded is sent again as `update-ready`: UpdatePrompt offers it.
      const info = await commands.checkForUpdates();
      if (info?.downloading) this.downloadingVersion = info.version;
      this.updateCheck = !info ? "uptodate" : info.downloading ? "downloading" : "ready";
    } catch (e) {
      this.updateCheck = "idle";
      fail(t.settings.checkFailed(String(e)));
    }
  };

  applyImport = async () => {
    if (this.importText === null || !this.importText.trim() || this.importing) return;
    this.importing = true;
    try {
      const report = await commands.importSettings(this.importText);
      pushToast({
        level: "info",
        message: t.settings.settingsImported(report.applied.length, report.ignored),
      });
      this.importText = null;
      // Reread everything from the backend: theme, language, pins, playback settings.
      setTimeout(() => location.reload(), 1500);
    } catch (e) {
      fail(e);
    } finally {
      this.importing = false;
    }
  };
}
