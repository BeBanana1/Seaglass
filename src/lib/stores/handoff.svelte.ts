// Playback handoff with the linked computer (gitea#414), phone side, and synced listening
// history (gitea#430). The backend keeps the link (Keystore) and does the exchanges; this store
// only keeps what the UI shows.

import { commands, events, type LinkPrefill, type LinkedComputer } from "../ipc";
import { t } from "../i18n.svelte";
import { platform } from "../platform.svelte";
import { closeMenu, menu, openMenu } from "./menu.svelte";
import { player } from "./player.svelte";
import { remoteControl, selectComputer, selectPhone } from "./remoteControl.svelte";
import { pushToast } from "./toasts.svelte";

export const handoff = $state<{
  linked: LinkedComputer | null;
  loaded: boolean;
  busy: boolean;
  syncing: boolean;
  prefill: LinkPrefill | null;
}>({
  linked: null,
  loaded: false,
  busy: false,
  syncing: false,
  prefill: null,
});

/** Reads the linked computer once (Android only: the desktop has no button). */
export async function loadLinkedComputer() {
  if (!platform.mobile || handoff.loaded) return;
  try {
    handoff.linked = await commands.linkedComputer();
    handoff.loaded = true;
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}

async function run(action: () => Promise<void>, done: string) {
  if (handoff.busy) return;
  handoff.busy = true;
  try {
    await action();
    pushToast({ level: "info", message: done });
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  } finally {
    handoff.busy = false;
  }
}

/** "Resume here": the computer's playback moves to the phone. */
export const pullHere = () => run(commands.handoffPull, t.handoff.pulled);

/** "Continue on the computer". */
export const pushToComputer = () => run(commands.handoffPush, t.handoff.pushed);

/** Unified device picker (#176): switch control target or transfer playback. */
export function openDeviceMenu(anchor: HTMLElement, opts?: { onSelectComputer?: () => void }) {
  if (menu.open?.from === anchor) return closeMenu();
  const rect = anchor.getBoundingClientRect();
  const host = handoff.linked?.host ?? "";
  openMenu({
    x: rect.left,
    y: rect.bottom + 4,
    aboveY: rect.top - 4,
    entries: [
      {
        label: t.handoff.thisPhone,
        icon: "devices",
        checked: !remoteControl.isComputer,
        action: () => void selectPhone(),
      },
      {
        label: t.handoff.computer(host),
        icon: "devices",
        checked: remoteControl.isComputer,
        action: () => {
          if (remoteControl.isComputer && remoteControl.connection !== "error") {
            opts?.onSelectComputer?.();
            return;
          }
          void selectComputer().then((ok) => {
            if (ok) opts?.onSelectComputer?.();
          });
        },
      },
      "separator",
      { label: t.handoff.pull, icon: "devices", action: pullHere },
      ...(player.currentTrack
        ? [{ label: t.handoff.push, icon: "devices" as const, action: pushToComputer }]
        : []),
    ],
    from: anchor,
  });
}

/** "Sync" in Settings: listening history exchanged right away (gitea#430). */
export async function syncHistoryNow() {
  if (handoff.syncing) return;
  handoff.syncing = true;
  try {
    const at = await commands.syncHistory(true);
    if (handoff.linked) handoff.linked = { ...handoff.linked, syncedAt: at };
    pushToast({ level: "info", message: t.handoff.synced });
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  } finally {
    handoff.syncing = false;
  }
}

/**
 * History views (home, statistics, recap): `reload` when plays arrive from the other
 * device. `sync`: also asks for a quiet sync (linked phone only; the backend skips it if
 * the last one is very recent). Returns the unsubscribe function.
 */
export function watchHistory(reload: () => void, sync = true): () => void {
  const unlisten = events.onHistorySynced(() => reload());
  if (sync && platform.mobile) {
    commands
      .syncHistory(false)
      .then((at) => {
        if (at !== null && handoff.linked) handoff.linked = { ...handoff.linked, syncedAt: at };
      })
      .catch((e) => console.info("history not synced", e));
  }
  return () => void unlisten.then((u) => u());
}
