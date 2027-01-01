// Modal dialogs (#113): `aria-modal` tells a screen reader to stay inside, but the browser does
// not keep keyboard focus there. `use:modal` on the `role="dialog"` element keeps Tab and
// Shift+Tab inside it, and gives focus back to what had it before the dialog opened (the button
// that opened it), when it closes. A dialog that does not move focus inside by itself gets it on
// the dialog element, so that a screen reader announces it and Tab starts from it. It also says how
// to leave the dialog, for Esc (`app/windowEvents.ts`) and Android's Back (`app/back.ts`, #416).

import { createSubscriber } from "svelte/reactivity";

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** A dialog is open over the page. Not "Now playing", a view the shortcuts of the app also serve. */
export function dialogOpen(): boolean {
  return document.querySelector('[aria-modal="true"]:not(.now-playing)') !== null;
}

/** How to leave each open dialog, the last opened at the end. */
const dialogs: { dismiss: () => void }[] = [];

/** Lets an effect that asks `canDismissDialog` run again when a dialog opens or closes (#515). */
let changed = () => {};
const follow = createSubscriber((update) => {
  changed = update;
  return () => (changed = () => {});
});

/** A dialog opens over the others; returns what to call once it is gone. */
export function stackDialog(dismiss: () => void): () => void {
  const entry = { dismiss };
  dialogs.push(entry);
  changed();
  return () => {
    const index = dialogs.indexOf(entry);
    if (index < 0) return;
    dialogs.splice(index, 1);
    changed();
  };
}

export function canDismissDialog(): boolean {
  follow();
  return dialogs.length > 0;
}

/** Leaves the dialog on top, or one step of it; it may refuse, while it is busy. */
export function dismissDialog() {
  dialogs.at(-1)?.dismiss();
}

/** Index to focus after Tab (`back` = Shift+Tab) from `current` among `count` focusable items,
 *  or `null` to let the browser move focus (it stays inside). `current` is -1 when focus is on the
 *  dialog itself or outside it. Pure logic, tested. */
export function wrapFocus(count: number, current: number, back: boolean): number | null {
  if (count === 0) return null;
  if (current < 0) return back ? count - 1 : 0;
  if (back && current === 0) return count - 1;
  if (!back && current === count - 1) return 0;
  return null;
}

function focusables(node: HTMLElement): HTMLElement[] {
  return [...node.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (e) => e.tabIndex >= 0 && e.getClientRects().length > 0,
  );
}

/** `dismiss` is what Esc and Android's Back do in this dialog, which has no handler of its own: its
 *  focus may be on the page, once the focused button is disabled (#460). Asked for every time, so that
 *  a new dialog cannot forget it; `null`, for as long as the dialog is open, for the views that
 *  `windowEvents.ts` and `back.ts` close themselves. */
export function modal(node: HTMLElement, dismiss: (() => void) | null) {
  let latest = dismiss;
  const unstack = dismiss && stackDialog(() => latest?.());
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Tab" || e.defaultPrevented) return;
    const items = focusables(node);
    if (items.length === 0) {
      e.preventDefault();
      node.focus();
      return;
    }
    const next = wrapFocus(
      items.length,
      items.indexOf(document.activeElement as HTMLElement),
      e.shiftKey,
    );
    if (next !== null) {
      e.preventDefault();
      items[next].focus();
    }
  }

  // After the dialog's own effects (a field it focuses), in the next task: "Now playing" left
  // focus on the player bar's cover, behind it.
  const initial = setTimeout(() => {
    if (!node.isConnected || node.contains(document.activeElement)) return;
    if (!node.hasAttribute("tabindex")) node.tabIndex = -1;
    node.focus({ preventScroll: true });
  });

  node.addEventListener("keydown", onKeydown);
  return {
    /** Another callback given to the same dialog (`use:modal={onClose}`): its place stays. */
    update(next: (() => void) | null) {
      latest = next;
    },
    destroy() {
      unstack?.();
      clearTimeout(initial);
      node.removeEventListener("keydown", onKeydown);
      // After the dialog is gone; only if nothing else took focus meanwhile (a menu, another
      // dialog) and the opener still exists.
      queueMicrotask(() => {
        const active = document.activeElement;
        if (opener?.isConnected && (!active || active === document.body)) opener.focus();
      });
    },
  };
}
