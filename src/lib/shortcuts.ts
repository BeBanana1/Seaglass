// In-app keyboard shortcuts that depend on the system (#371): Ctrl on Windows and Linux, ⌘ on
// macOS, where a few keys change too because the system or its text fields already use them:
// ⌘M minimizes a window, ⌥← moves by a word, F11 shows the desktop.
// Recognized here, run by `app/windowEvents.ts`; the same place gives the text shown for each.

import { platform } from "./platform.svelte";

export type Shortcut =
  | "palette"
  | "settings"
  | "mini"
  | "selectAll"
  | "zoomIn"
  | "zoomOut"
  | "zoomReset"
  | "volumeUp"
  | "volumeDown"
  | "back"
  | "forward"
  | "fullscreen";

type KeyInfo = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

/** With the main modifier alone: Ctrl, or ⌘ on macOS. */
const PRIMARY: Record<string, Shortcut> = {
  k: "palette",
  ",": "settings",
  a: "selectAll",
  "+": "zoomIn",
  "=": "zoomIn",
  "-": "zoomOut",
  "0": "zoomReset",
  arrowup: "volumeUp",
  arrowdown: "volumeDown",
};

const HISTORY: Record<string, Shortcut> = { arrowleft: "back", arrowright: "forward" };

/** Characters some layouts only write with Shift: `0` on a French keyboard, `+` on a US one. */
const SHIFT_ALLOWED = /^[^a-z]$/;

/** The shortcut these keys make, or `null`. One more modifier makes another shortcut, often one of
 *  the system or of another app: `Ctrl+Alt+↑` is a global one here (#460). */
export function pressed(e: KeyInfo, mac = platform.mac): Shortcut | null {
  const key = e.key.toLowerCase();
  // On macOS, F11 shows the desktop, and ⌃⌘F comes from the menu bar (`integrations/menu_bar.rs`).
  if (key === "f11") return mac ? null : "fullscreen";
  const held = [e.ctrlKey && "ctrl", e.altKey && "alt", e.metaKey && "meta"].filter(Boolean);
  if (held.length !== 1) return null;
  const primary = held[0] === (mac ? "meta" : "ctrl");
  // ⌘M belongs to the system: ⇧⌘M, as in Apple's own player.
  if (primary && key === "m") return e.shiftKey === mac ? "mini" : null;
  if (e.shiftKey && !SHIFT_ALLOWED.test(key)) return null;
  if (primary && Object.hasOwn(PRIMARY, key)) return PRIMARY[key];
  if (held[0] === (mac ? "meta" : "alt") && Object.hasOwn(HISTORY, key)) return HISTORY[key];
  return null;
}

/** Windows and Linux, then macOS. */
const LABELS = {
  palette: ["Ctrl+K", "⌘K"],
  settings: ["Ctrl+,", "⌘,"],
  mini: ["Ctrl+M", "⇧⌘M"],
  zoomIn: ["Ctrl++", "⌘+"],
  zoomOut: ["Ctrl+-", "⌘-"],
  zoomReset: ["Ctrl+0", "⌘0"],
  volumeUp: ["Ctrl+↑", "⌘↑"],
  volumeDown: ["Ctrl+↓", "⌘↓"],
  back: ["Alt+←", "⌘←"],
  forward: ["Alt+→", "⌘→"],
  fullscreen: ["F11", "⌃⌘F"],
} as const;

/** Text shown for a shortcut: `Ctrl+K`, or `⌘K` on macOS. */
export function shortcutLabel(id: keyof typeof LABELS, mac = platform.mac): string {
  return LABELS[id][mac ? 1 : 0];
}
