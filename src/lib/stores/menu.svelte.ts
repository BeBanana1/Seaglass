// The app's single context menu (right click, "…" button), shown by
// components/ContextMenu.svelte.

import type { IconName } from "../../components/Icon.svelte";

export interface MenuItem {
  label: string;
  icon?: IconName;
  filled?: boolean;
  /** Choice in a list of options (sort, gitea#182): a check mark instead of the icon if true. */
  checked?: boolean;
  action: () => unknown;
}

export type MenuEntry = MenuItem | "separator";

export interface OpenMenu {
  /** Window coordinates (CSS pixels); the menu moves back in if it overflows. */
  x: number;
  y: number;
  /** Bottom edge anchor when flipping upward above a bottom control (mini player). */
  aboveY?: number;
  entries: MenuEntry[];
  /** Element that opened the menu: it gets the focus back on a keyboard close or a choice. */
  from: HTMLElement | null;
  /** Element the menu is about (track row), highlighted while the menu is open. */
  owner?: HTMLElement;
}

export const menu = $state<{ open: OpenMenu | null }>({ open: null });

/** Size of the window when the menu was opened. */
let openedIn = "";
const windowSize = () => `${globalThis.innerWidth}x${globalThis.innerHeight}`;

export function openMenu(open: OpenMenu) {
  openedIn = windowSize();
  menu.open = open;
}

export function closeMenu() {
  menu.open = null;
}

/**
 * The window's `resize`: closes the menu, whose position no longer means anything, but only if
 * the size did change. Android's WebView also fires it, with the same size, when the on-screen
 * keyboard goes away, and opening a menu is what closes the keyboard: it takes the focus (#334).
 */
export function menuWindowResized() {
  if (menu.open && windowSize() !== openedIn) closeMenu();
}

/**
 * Position of a menu opened by a `contextmenu` event: at the cursor, or under the target
 * element when it comes from the keyboard (Menu key, Shift+F10), which gives no coordinates.
 */
export function menuPosition(e: MouseEvent, fallback: HTMLElement): { x: number; y: number } {
  if (e.clientX !== 0 || e.clientY !== 0) return { x: e.clientX, y: e.clientY };
  const rect = fallback.getBoundingClientRect();
  return { x: rect.left, y: rect.bottom };
}
