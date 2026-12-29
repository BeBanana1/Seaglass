// Swipes on Android: a track row to the right adds the track to the queue (gitea#174), the cover and
// the mini player change track, "Now playing" closes downwards (#439).
// Deliberately not very sensitive, so that scrolling never triggers anything:
// - `touch-action` (the element's CSS) leaves the browser the directions the gesture does not take:
//   it cancels the gesture (`pointercancel`) as soon as it scrolls;
// - direction decided after LOCK px, gesture abandoned if it is not clearly one of those offered;
// - triggered only beyond a share of the element's size, on release.
// The movement goes through CSS variables and classes set here, without Svelte state: nothing
// is recomputed on every frame of the finger. The component's CSS says what follows the finger.

export type SwipeDirection = "left" | "right" | "down";

/** Distance before deciding the direction (px). */
const LOCK = 12;
/** The gesture must be at least DOMINANCE times longer in its direction than across it. */
const DOMINANCE = 2;
/** Screen edges reserved for Android's Back with gesture navigation (px). */
const EDGE = 24;
/** Trigger threshold: share of the width (of the height downwards), with a minimum in px. */
const RATIO = 0.35;
const RATIO_DOWN = 0.15;
const MIN_DISTANCE = 96;
/** Duration of the element's return to its place (ms), like the CSS transition. */
const RELEASE_MS = 180;
/** A drag there moves the slider, whatever its direction. */
const SLIDER = 'input[type="range"], [role="slider"]';

export interface SwipeOptions {
  enabled: boolean;
  /** What a swipe does, by direction. One without an action is left alone: nothing moves. */
  left?: () => void;
  right?: () => void;
  down?: () => void;
  /** Where the element goes after a swipe that triggers (always back to its place otherwise):
   *  - `back` (default): to its place;
   *  - `through`: out on that side, then in from the other one (another track takes its place),
   *    or back from the same side if `key` has not changed;
   *  - `out`: out, and the action comes once it is there (a view that closes). */
  after?: "back" | "through" | "out";
  /** What the element shows (a track's id), for `through`: Previous may only restart the track, and
   *  only the backend knows. */
  key?: unknown;
}

export function swipe(node: HTMLElement, options: SwipeOptions) {
  let opts = options;
  let pointer: number | null = null;
  let phase: "idle" | "pending" | "swiping" = "idle";
  let direction: SwipeDirection = "right";
  let x0 = 0;
  let y0 = 0;
  /** Distance in the gesture's direction, never negative. */
  let distance = 0;
  let size = { width: 0, height: 0 };
  /** Started on a screen edge: only a vertical swipe is ours. */
  let onEdge = false;
  /** A swipe has just ended: the click that follows is not a press on the element. */
  let swallowClick = false;
  let releaseTimer: ReturnType<typeof setTimeout> | undefined;
  /** On its way out, the action still to come: nothing interrupts it. */
  let leaving = false;
  let attached = false;

  /** Reduced animations (`data-motion`, gitea#351): the CSS moves nothing, so nothing to wait for. */
  const still = () => node.ownerDocument?.documentElement.dataset.motion === "reduced";

  const threshold = () =>
    direction === "down"
      ? Math.max(MIN_DISTANCE, size.height * RATIO_DOWN)
      : Math.max(MIN_DISTANCE, size.width * RATIO);

  function stop() {
    pointer = null;
    phase = "idle";
  }

  /** Moves the element by `by` px in the gesture's direction (against it when negative). */
  function place(by: number) {
    if (direction === "down") node.style.setProperty("--swipe-y", `${by}px`);
    else node.style.setProperty("--swipe-x", `${direction === "left" ? -by : by}px`);
    node.style.setProperty("--swipe-fade", String(Math.min(1, Math.abs(by) / 48)));
  }

  function clear() {
    leaving = false;
    node.classList.remove("swiping", "swipe-release");
    for (const name of ["--swipe-x", "--swipe-y", "--swipe-fade"]) node.style.removeProperty(name);
  }

  /** Slides to `by` px, then calls `then`. */
  function glide(by: number, then: () => void) {
    node.classList.remove("swipe-armed");
    node.classList.add("swipe-release");
    place(by);
    clearTimeout(releaseTimer);
    releaseTimer = setTimeout(then, RELEASE_MS);
  }

  const release = () => glide(0, clear);

  function trigger(run: () => void) {
    const after = opts.after ?? "back";
    if (after === "back" || still()) {
      release();
      run();
    } else if (after === "through") {
      const before = opts.key;
      run();
      // The screen's width: nothing of the element is left in sight when it changes side.
      glide(window.innerWidth, () => {
        if (before !== undefined && opts.key === before) return release();
        // To the other side at once, without the transition, then in.
        node.classList.remove("swipe-release");
        place(-window.innerWidth);
        void node.offsetWidth;
        release();
      });
    } else {
      leaving = true;
      glide(direction === "down" ? size.height : window.innerWidth, () => {
        leaving = false;
        run();
        // Never left out of sight, should the action not remove the element.
        release();
      });
    }
  }

  function onDown(e: PointerEvent) {
    if (!opts.enabled || leaving || !e.isPrimary || e.button !== 0) return;
    if ((e.target as Element | null)?.closest?.(SLIDER)) return;
    pointer = e.pointerId;
    phase = "pending";
    x0 = e.clientX;
    y0 = e.clientY;
    distance = 0;
    onEdge = e.clientX < EDGE || e.clientX > window.innerWidth - EDGE;
  }

  /** Direction of a movement, `null` if it is not clear or has no action. */
  function directionOf(mx: number, my: number): SwipeDirection | null {
    const across = Math.abs(mx);
    const along = Math.abs(my);
    let found: SwipeDirection;
    if (across >= DOMINANCE * along) {
      if (onEdge) return null;
      found = mx < 0 ? "left" : "right";
    } else if (my > 0 && along >= DOMINANCE * across) {
      found = "down";
    } else return null;
    return opts[found] ? found : null;
  }

  function onMove(e: PointerEvent) {
    if (e.pointerId !== pointer || phase === "idle") return;
    const mx = e.clientX - x0;
    const my = e.clientY - y0;
    if (phase === "pending") {
      if (Math.hypot(mx, my) < LOCK) return;
      const found = directionOf(mx, my);
      if (!found) return stop();
      direction = found;
      phase = "swiping";
      const { width, height } = node.getBoundingClientRect();
      size = { width, height };
      // Keeps the finger even if it leaves the element; fails if the pointer is no longer active.
      try {
        node.setPointerCapture(e.pointerId);
      } catch {
        /* without capture, the gesture continues as long as the finger stays on the element */
      }
      clearTimeout(releaseTimer);
      clear();
      node.classList.add("swiping");
    }
    distance = Math.max(0, direction === "down" ? my : direction === "left" ? -mx : mx);
    place(distance);
    node.classList.toggle("swipe-armed", distance >= threshold());
  }

  function onUp(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    const swiped = phase === "swiping";
    // The action may have gone during the gesture (last track of the queue).
    const run = swiped && distance >= threshold() ? opts[direction] : undefined;
    stop();
    if (!swiped) return;
    // The possible click arrives right after `pointerup`, in the same task.
    swallowClick = true;
    setTimeout(() => (swallowClick = false), 0);
    if (run) trigger(run);
    else release();
  }

  function onCancel(e: PointerEvent) {
    if (e.pointerId !== pointer) return;
    const swiped = phase === "swiping";
    stop();
    if (swiped) release();
  }

  // Capture phase: before the handlers of the element and its buttons.
  function onClick(e: MouseEvent) {
    if (!swallowClick) return;
    swallowClick = false;
    e.preventDefault();
    e.stopPropagation();
  }

  function onContextmenu(e: MouseEvent) {
    if (phase !== "swiping") return;
    e.preventDefault();
    e.stopPropagation();
  }

  function attach() {
    if (attached) return;
    attached = true;
    node.addEventListener("pointerdown", onDown);
    node.addEventListener("pointermove", onMove);
    node.addEventListener("pointerup", onUp);
    node.addEventListener("pointercancel", onCancel);
    node.addEventListener("click", onClick, true);
    node.addEventListener("contextmenu", onContextmenu, true);
  }

  function detach() {
    if (!attached) return;
    attached = false;
    node.removeEventListener("pointerdown", onDown);
    node.removeEventListener("pointermove", onMove);
    node.removeEventListener("pointerup", onUp);
    node.removeEventListener("pointercancel", onCancel);
    node.removeEventListener("click", onClick, true);
    node.removeEventListener("contextmenu", onContextmenu, true);
  }

  if (opts.enabled) attach();

  return {
    update(next: SwipeOptions) {
      opts = next;
      if (opts.enabled) {
        attach();
        return;
      }
      detach();
      if (phase !== "idle") {
        const swiped = phase === "swiping";
        stop();
        if (swiped) release();
      }
    },
    destroy() {
      clearTimeout(releaseTimer);
      detach();
    },
  };
}
