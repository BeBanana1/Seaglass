// Answers that come too late (#348, #415, #540, #545): two different questions, asked by every page
// that shows one album, one playlist…

import { onDestroy } from "svelte";

/** Requests of which only the last one counts. */
export interface LatestRequest {
  /** A new request starts: the former ones are out of date. The function returned says whether this
   *  one is too, to ask before using its answer or its error. */
  start(): () => boolean;
  /** Nothing is expected anymore: what is under way is out of date. Returned as the cleanup of an
   *  `$effect`, it covers both another target and the page being closed. */
  cancel(): void;
}

export function latestRequest(): LatestRequest {
  let last = 0;
  return {
    start() {
      const asked = ++last;
      return () => asked !== last;
    },
    cancel() {
      last++;
    },
  };
}

/** For a change made on `target` (rename, delete, add): whether the page now shows something else, or
 *  is closed. Unlike `latestRequest`, reading the same page again in between does not matter. To be
 *  called while the component is created; `shown` reads its property, which keeps its last value
 *  once the page is closed. */
export function pageLeft<T>(shown: () => T): (target: T) => boolean {
  let closed = false;
  onDestroy(() => (closed = true));
  return (target) => closed || target !== shown();
}
