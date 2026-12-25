// Long track lists (#345): the rows go by chunks, and past `WHOLE_UP_TO` rows only the chunks
// around the screen exist. The others keep their place with an empty block of the same height, so
// the scrollbar, Back and "jump to the end" behave as if everything were there.
import { untrack } from "svelte";

/** Rows created or removed together: about 12 ms on the phone, less than a frame. */
export const CHUNK = 20;
/** Up to this many rows, all of them are created and stay: scrolling them is smooth on the phone
 *  (docs/android.md, "WebView work, #277"), and no fling can outrun them. */
export const WHOLE_UP_TO = 500;
/** Shown at once in any new list, before anything is known of the screen (gitea#181). */
export const FIRST_CHUNKS = 2;
/** Kept ready above and below the screen, as a share of its height. */
const MARGIN = 1;

export const chunkOf = (row: number) => Math.floor(row / CHUNK);
export const chunkCount = (rows: number) => Math.ceil(rows / CHUNK);

/** What the browser says of a chunk that came near the screen or left it. */
export interface ChunkMove {
  chunk: number;
  near: boolean;
  /** Its height on screen, and its number of rows. */
  height: number;
  rows: number;
}

interface Edges {
  top: number;
  bottom: number;
}

/** Whether `box` is on the screen or within `MARGIN` of it, as the observer will say later. */
export function isNear(box: Edges, screen: Edges): boolean {
  const margin = (screen.bottom - screen.top) * MARGIN;
  return box.bottom >= screen.top - margin && box.top <= screen.bottom + margin;
}

const firstChunks = () => new Set(Array.from({ length: FIRST_CHUNKS }, (_, i) => i));

/** Closest ancestor that scrolls: the margin only counts from the observer's own root. */
function scroller(el: HTMLElement): HTMLElement | null {
  for (let up = el.parentElement; up; up = up.parentElement) {
    if (/auto|scroll/.test(getComputedStyle(up).overflowY)) return up;
  }
  return null;
}

export class RowWindow {
  /** Chunks to create. Replaced as a whole: read by every chunk, changed a few times a second. */
  #shown = $state.raw<ReadonlySet<number>>(firstChunks());
  #near = new Set<number>();
  /** Height of a row in the chunks already seen: notes make some lists uneven. */
  #heights = new Map<number, number>();

  /** `held`: a chunk that must stay although far away (focus, open menu). */
  constructor(private readonly held: (chunk: number) => boolean = () => false) {}

  has(chunk: number): boolean {
    return this.#shown.has(chunk);
  }

  /** CSS height of the empty block that stands for a chunk of `rows` rows. */
  height(chunk: number, rows: number): string {
    const row = this.#heights.get(chunk);
    return row === undefined ? `calc(var(--row-height, 52px) * ${rows})` : `${row * rows}px`;
  }

  moved(moves: ChunkMove[]) {
    for (const { chunk, near, height, rows } of moves) {
      if (near) this.#near.add(chunk);
      else this.#near.delete(chunk);
      // Still there: its real height, before the empty block takes its place. None in a hidden list.
      if (this.#shown.has(chunk) && rows > 0 && height > 0) this.#heights.set(chunk, height / rows);
    }
    const shown = new Set(this.#near);
    for (const chunk of this.#shown) if (this.held(chunk)) shown.add(chunk);
    if (shown.size !== this.#shown.size || [...shown].some((c) => !this.#shown.has(c))) {
      this.#shown = shown;
    }
  }

  /** Other rows, or another order: what was known of the chunks no longer holds. To call before
   *  they are rendered, then `follow`. */
  restart() {
    this.#near.clear();
    this.#heights.clear();
    this.#shown = firstChunks();
  }

  /**
   * Follows the chunks of `list` (its children, in order) for a list of `rows` rows. To call again
   * when their number or order changes; returns how to stop.
   */
  follow(list: HTMLElement, rows: number): () => void {
    // Before anything is painted: Back restores the scroll position on the next frame.
    const row = list.querySelector(":scope > * > *")?.getBoundingClientRect().height;
    if (row) list.style.setProperty("--row-height", `${row}px`);
    this.#near.clear();
    const chunks = new Map(Array.from(list.children, (el, i) => [el, i]));
    const root = scroller(list);
    const move = (el: Element, near: boolean, height: number): ChunkMove => {
      const chunk = chunks.get(el) ?? 0;
      return { chunk, near, height, rows: Math.min(CHUNK, rows - chunk * CHUNK) };
    };
    // The observer only answers after a frame, which would show empty blocks: a first look now.
    if (list.offsetHeight > 0) {
      const screen = root?.getBoundingClientRect() ?? { top: 0, bottom: innerHeight };
      const moves = Array.from(chunks.keys(), (el) => {
        const box = el.getBoundingClientRect();
        return move(el, isNear(box, screen), box.height);
      });
      // `moved` reads what is shown: the effect that calls this must not run again for it.
      untrack(() => this.moved(moves));
    }
    const observer = new IntersectionObserver(
      (entries) =>
        this.moved(
          entries.map((e) => move(e.target, e.isIntersecting, e.boundingClientRect.height)),
        ),
      { root, rootMargin: `${MARGIN * 100}% 0px` },
    );
    for (const el of chunks.keys()) observer.observe(el);
    return () => observer.disconnect();
  }
}
