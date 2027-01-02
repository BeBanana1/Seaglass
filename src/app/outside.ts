// Requests from outside the app: notification, `seaglass://` links, pins, shared links.
// Rust keeps each one until the UI takes it, once.

import type { Shell } from "./shell.svelte";
import { commands, events } from "../lib/ipc";
import { player } from "../lib/stores/player.svelte";
import { playPin } from "../lib/pins";
import { pushToast } from "../lib/stores/toasts.svelte";
import { platform } from "../lib/platform.svelte";
import { openSharedLink } from "../lib/links";
import { go } from "../lib/stores/nav.svelte";
import { handoff } from "../lib/stores/handoff.svelte";

// Tap on the Android notification (gitea#163): request kept by Rust, taken once (also at
// startup, if the notification reopened the app).
async function openFromNotification(shell: Shell) {
  if (!(await commands.takeNowPlayingRequest().catch(() => false))) return;
  if (shell.signedIn && player.state.track) {
    shell.driveOpen = false;
    shell.nowPlayingOpen = true;
    shell.nowPlayingFromOutside = true;
  }
}

// `seaglass://drive` link or app shortcut (gitea#193): request kept by Rust, taken once (also
// at startup). Signed out, it is dropped: there is nothing to play there.
async function openDriveFromOutside(shell: Shell) {
  if (!(await commands.takeDriveRequest().catch(() => false))) return;
  if (!shell.signedIn) return;
  shell.nowPlayingOpen = false;
  shell.driveOpen = true;
}

// Pin shortcut (long press on the icon) or `seaglass://pin/…` link (gitea#335): the pin plays
// like a driving mode tile, then "Now playing" opens. Signed out, the request is dropped.
async function playPinFromOutside(shell: Shell) {
  const pin = await commands.takePinRequest().catch(() => null);
  if (!pin || !shell.signedIn) return;
  try {
    await playPin(pin, player.state.shuffle);
    shell.driveOpen = false;
    shell.nowPlayingOpen = true;
    shell.nowPlayingFromOutside = true;
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}

// Link shared from another app (gitea#203): only when signed in, otherwise it waits.
export async function openShared(shell: Shell) {
  if (!shell.signedIn) return;
  // Only for a link (#540): this also runs at each start and sign-in, with nothing to open.
  await openSharedLink(() => {
    shell.driveOpen = false;
    shell.nowPlayingOpen = false;
  });
}

// `seaglass://link?host=…&code=…` from the PC's web remote (#202): opens Settings › Connections
// and pre-fills both manual linking fields without auto-linking.
async function openComputerLinkFromOutside(shell: Shell) {
  const prefill = await commands.takeComputerLinkPrefill().catch(() => null);
  if (!prefill) return;
  handoff.prefill = prefill;
  shell.driveOpen = false;
  shell.nowPlayingOpen = false;
  go({ name: "settings", section: "connections" });
}

/** Listens for the requests and takes those already waiting at startup. */
export function listenOutside(shell: Shell) {
  // Shared link (Android, gitea#203) or a tapped new releases notification (gitea#435).
  void events.onSharedLink(() => openShared(shell));
  void openShared(shell);
  if (platform.mobile) {
    void events.onOpenNowPlaying(() => openFromNotification(shell));
    void openFromNotification(shell);
    void events.onOpenDrive(() => openDriveFromOutside(shell));
    void openDriveFromOutside(shell);
    void events.onOpenPin(() => playPinFromOutside(shell));
    void playPinFromOutside(shell);
    void events.onOpenLinkComputer(() => openComputerLinkFromOutside(shell));
    void openComputerLinkFromOutside(shell);
  }
}
