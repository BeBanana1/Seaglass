// Pinning by HTML5 drag and drop on the sidebar, and reordering the pins there (#505, desktop). Not
// `Reorder`: what is dragged often comes from elsewhere, a card or a playlist of the library tree,
// and has no row in the list. Where it goes is kept as the pin that will follow it, not as an
// index: the list can change before the drop is saved.

import type { Pin } from "./ipc";
import { pushToast } from "./stores/toasts.svelte";
import { pinKey, placePin, ui } from "./stores/ui.svelte";

export class PinDrag {
  /** Card, playlist of the tree or pin being dragged. */
  pin = $state.raw<Pin | null>(null);
  /** Insertion slot: before the pin `slot` (= length: at the end), `null` away from the list. */
  slot = $state<number | null>(null);
  /** Its row if it is pinned already, otherwise -1. */
  readonly from = $derived.by(() => {
    if (!this.pin) return -1;
    const key = pinKey(this.pin);
    return ui.settings.pins.findIndex((p) => pinKey(p) === key);
  });

  private starting: ReturnType<typeof setTimeout> | undefined;

  dragstart(e: DragEvent, pin: Pin) {
    this.end();
    if (e.dataTransfer) {
      // Like `FolderDrag`: a playlist of the tree goes to either from the same drag.
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", "");
    }
    // The sidebar shows where to drop. Chromium gives up a drag whose source moves during
    // `dragstart`, which the rows of the tree could then do.
    this.starting = setTimeout(() => (this.pin = pin));
  }

  /** On the list; `rows`: those of the pins, in order. */
  dragover(e: DragEvent, rows: Iterable<Element>) {
    if (!this.pin) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    const middles = Array.from(rows, (row) => {
      const { top, height } = row.getBoundingClientRect();
      return top + height / 2;
    });
    const next = middles.findIndex((middle) => e.clientY < middle);
    this.slot = next < 0 ? middles.length : next;
  }

  /** On the list: nothing to show once it is left. */
  dragleave(e: DragEvent) {
    const left = e.currentTarget as HTMLElement;
    if (!left.contains(e.relatedTarget as Node | null)) this.slot = null;
  }

  async drop(e: DragEvent) {
    const { pin, slot } = this;
    const moves = slot !== null && this.marker(slot);
    this.end();
    if (!pin || slot === null) return;
    e.preventDefault();
    // In its own place: nothing to save, even if the pin after it leaves meanwhile.
    if (!moves) return;
    try {
      await placePin(pin, ui.settings.pins[slot] ?? null);
    } catch (error) {
      pushToast({ level: "error", message: String(error) });
    }
  }

  end() {
    clearTimeout(this.starting);
    this.pin = null;
    this.slot = null;
  }

  /** Insertion marker before `slot`, except where the drop would change nothing. */
  marker(slot: number): boolean {
    const { from } = this;
    return this.slot === slot && (from < 0 || (slot !== from && slot !== from + 1));
  }
}

/** The one of the app: a drag starts in a page and ends in the sidebar. */
export const pinDrag = new PinDrag();
