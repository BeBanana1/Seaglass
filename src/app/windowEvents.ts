// Window handlers: keyboard shortcuts, mouse side buttons, pasted link, WebView2's context
// menu, focus of the text fields on Android.

import type { Shell } from "./shell.svelte";
import { commands, type MenuAction } from "../lib/ipc";
import { runAction } from "../lib/actions";
import { togglePalette } from "../lib/stores/palette.svelte";
import { closeMenu, menu } from "../lib/stores/menu.svelte";
import { platform } from "../lib/platform.svelte";
import { canDismissDialog, dialogOpen, dismissDialog } from "../lib/modal";
import { pressed } from "../lib/shortcuts";
import { appWindow, setFullscreen } from "../lib/stores/window.svelte";
import { openTidalLink } from "../lib/links";
import { selection } from "../lib/stores/selection.svelte";

// Fields that never open the keyboard (`typing.svelte.ts`).
const NOT_TEXT = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "radio",
  "range",
  "reset",
  "submit",
]);

function isTextField(el: EventTarget | null): boolean {
  if (el instanceof HTMLTextAreaElement) return true;
  return el instanceof HTMLInputElement && !NOT_TEXT.has(el.type);
}

export function onFocusChange(shell: Shell, e: FocusEvent) {
  if (!platform.mobile) return;
  shell.typing.focused = isTextField(e.type === "focusin" ? e.target : e.relatedTarget);
}

/** Esc closes what is on top, as Android's Back (`back.ts`), wherever the focus is. The menu stops
 *  the key when it has the focus, as do the fields that give it a meaning of their own. */
export function onEscape(shell: Shell) {
  if (menu.open) closeMenu();
  // It may refuse, while it is busy: nothing under it closes instead (#460).
  else if (canDismissDialog()) dismissDialog();
  // Window full screen (gitea#131), separate from "Now playing"; Esc leaves it first, like a
  // video, then closes the view on the second press.
  else if (appWindow.fullscreen) setFullscreen(false);
  else if (shell.nowPlayingOpen) shell.nowPlayingOpen = false;
  else if (shell.driveOpen) shell.driveOpen = false;
  else selection.clear();
}

/** What Space already does something with: pressing it, opening it, following it. */
const TAKES_SPACE =
  'button, select, summary, a[href], [role="button"], [role^="menuitem"], [role="option"]';

export function onKeydown(shell: Shell, e: KeyboardEvent) {
  const target = e.target instanceof Element ? e.target : null;
  const typing = target?.closest("input, textarea, [contenteditable]") != null;
  const shortcut = pressed(e);
  if (shortcut === "fullscreen" && !platform.mobile) {
    e.preventDefault();
    runAction("window.fullscreen");
    return;
  }
  if (e.key === "Escape") {
    onEscape(shell);
    return;
  }
  // Interface size (gitea#337), as in a browser; Android has its own setting.
  if (
    !platform.mobile &&
    (shortcut === "zoomIn" || shortcut === "zoomOut" || shortcut === "zoomReset")
  ) {
    e.preventDefault();
    runAction(`window.${shortcut}`);
    return;
  }
  // Settings stay reachable when signed out (theme, cache).
  if (shortcut === "settings") {
    e.preventDefault();
    runAction("go.settings");
    return;
  }
  if (!shell.signedIn) return;
  // Desktop mini player (gitea#384).
  if (shortcut === "mini" && !platform.mobile) {
    e.preventDefault();
    runAction("window.mini");
    return;
  }
  // Command palette (gitea#412) on desktop; Android keeps the Search page.
  if (shortcut === "palette") {
    e.preventDefault();
    if (platform.mobile) runAction("go.search");
    else togglePalette();
  } else if (e.key === "/" && !typing && !dialogOpen()) {
    e.preventDefault();
    runAction("go.search");
  } else if (
    shortcut === "selectAll" &&
    !typing &&
    !shell.nowPlayingOpen &&
    !menu.open &&
    !dialogOpen()
  ) {
    // Multiple selection (gitea#332): the whole shown (filtered) list; without a track list on
    // the page, or behind a dialog, Ctrl+A keeps its usual meaning.
    if (selection.selectAll()) e.preventDefault();
  } else if (e.key === " " && !typing && !target?.closest(TAKES_SPACE)) {
    // Space presses the focused button and opens the focused list (#412).
    e.preventDefault();
    // Not through `runAction`: with no track loaded, Space still goes to the backend.
    void commands.togglePause().catch(() => {});
  } else if (shortcut === "back" || shortcut === "forward") {
    if (platform.mac) {
      // In a text field, ⌘← goes to the start of the line.
      if (typing) return;
      // A key nobody handles makes macOS beep.
      e.preventDefault();
    }
    runAction(`go.${shortcut}`);
  } else if ((shortcut === "volumeUp" || shortcut === "volumeDown") && !typing) {
    e.preventDefault();
    runAction(`play.${shortcut}`);
  }
}

/** Items of the macOS menu bar (#371) that are actions of the registry. */
const MENU_ACTIONS: Record<Exclude<MenuAction, "palette">, string> = {
  settings: "go.settings",
  back: "go.back",
  forward: "go.forward",
  zoomIn: "window.zoomIn",
  zoomOut: "window.zoomOut",
  zoomReset: "window.zoomReset",
};

export function runMenuAction(shell: Shell, action: MenuAction) {
  if (action !== "palette") runAction(MENU_ACTIONS[action]);
  else if (shell.signedIn) togglePalette();
}

// Mouse side buttons (#222): back (3) and forward (4), the same on WebView2 and WebKitGTK.
// The default action is prevented on both press and release, so the WebView does nothing
// of its own; the page changes on release, as in a browser. Desktop only: Android keeps
// its system Back.
const MOUSE_BACK = 3;
const MOUSE_FORWARD = 4;

export function onMouseSideButton(e: MouseEvent) {
  if (platform.mobile || (e.button !== MOUSE_BACK && e.button !== MOUSE_FORWARD)) return;
  e.preventDefault();
  if (e.type === "mouseup") runAction(e.button === MOUSE_BACK ? "go.back" : "go.forward");
}

// No WebView2 menu (Back, Refresh, Print…) outside text fields and selections, where it is
// used to copy and paste. The app's menus call `preventDefault` before.
export function onContextmenu(e: MouseEvent) {
  if (e.defaultPrevented) return;
  const target = e.target instanceof Element ? e.target : null;
  const editable = target?.closest("input, textarea, [contenteditable]") != null;
  const selected = (window.getSelection()?.toString() ?? "") !== "";
  if (!editable && !selected) e.preventDefault();
}

// TIDAL link pasted outside a text field (gitea#203): opens its page.
export function onPaste(shell: Shell, e: ClipboardEvent) {
  if (!shell.signedIn) return;
  const target = e.target as HTMLElement | null;
  if (target?.closest?.("input, textarea, [contenteditable]")) return;
  const text = e.clipboardData?.getData("text/plain");
  if (text) void openTidalLink(text);
}
