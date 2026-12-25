// Scroll position of each page of the history: Back and Forward return to where the page was
// left, as in a browser; a page opened anew starts from the top.

/** What is needed of the scrolling element (`<main>`). */
export type Scroller = Pick<
  HTMLElement,
  "scrollTop" | "scrollHeight" | "clientHeight" | "addEventListener"
>;

/** A page left by Back may load again and a long list renders in several steps: the position is
 *  asked for again until the page is tall enough, for this long at most. */
const GIVE_UP_AFTER = 5000;

export class ScrollMemory {
  /** By history entry: a page reopened from a link is another entry, hence at the top. An entry
   *  dropped from the history leaves with it. */
  #positions = new WeakMap<object, number>();
  #shown: object | null = null;
  #target: number | null = null;
  #running: AbortController | null = null;

  /** Before the page changes, while the old one is still in place. */
  leave(top: number) {
    // Left before its position could be restored: that position still stands.
    if (this.#shown) this.#positions.set(this.#shown, this.#target ?? top);
    this.#stop();
  }

  /** Once the new page is in place. */
  enter(entry: object, main: Scroller) {
    this.#stop();
    this.#shown = entry;
    const target = this.#positions.get(entry) ?? 0;
    main.scrollTop = target;
    if (target <= main.scrollHeight - main.clientHeight) return;

    this.#target = target;
    const running = new AbortController();
    this.#running = running;
    const { signal } = running;
    // The user scrolls by themselves: the page no longer moves on its own.
    for (const type of ["wheel", "touchstart", "pointerdown", "keydown"]) {
      main.addEventListener(type, () => this.#stop(), { signal, passive: true });
    }
    const start = performance.now();
    const retry = () => {
      if (signal.aborted) return;
      main.scrollTop = target;
      const reached = target <= main.scrollHeight - main.clientHeight;
      if (reached || performance.now() - start > GIVE_UP_AFTER) this.#stop();
      else requestAnimationFrame(retry);
    };
    requestAnimationFrame(retry);
  }

  #stop() {
    this.#running?.abort();
    this.#running = null;
    this.#target = null;
  }
}
