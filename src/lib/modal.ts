// Modal dialogs (#113): `aria-modal` tells a screen reader to stay inside, but the browser does
// not keep keyboard focus there. `use:modal` on the `role="dialog"` element keeps Tab and
// Shift+Tab inside it, and gives focus back to what had it before the dialog opened (the button
// that opened it), when it closes.

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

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

export function modal(node: HTMLElement) {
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

  node.addEventListener("keydown", onKeydown);
  return {
    destroy() {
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
