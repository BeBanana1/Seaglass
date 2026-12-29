import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { swipe, type SwipeOptions } from "./swipe";

// Fake element: just what `swipe` reads and writes, without a simulated DOM.
class FakeRow extends EventTarget {
  readonly classes = new Set<string>();
  readonly vars = new Map<string, string>();
  captured: number | null = null;

  classList = {
    add: (...names: string[]) => names.forEach((n) => this.classes.add(n)),
    remove: (...names: string[]) => names.forEach((n) => this.classes.delete(n)),
    toggle: (name: string, force: boolean) =>
      force ? this.classes.add(name) : this.classes.delete(name),
  };

  style = {
    setProperty: (name: string, value: string) => this.vars.set(name, value),
    removeProperty: (name: string) => this.vars.delete(name),
  };

  ownerDocument = { documentElement: { dataset: {} as Record<string, string> } };
  offsetWidth = 0;

  constructor(
    private readonly width = 400,
    private readonly height = 60,
  ) {
    super();
  }

  getBoundingClientRect() {
    return { width: this.width, height: this.height };
  }

  setPointerCapture(id: number) {
    this.captured = id;
  }
}

function pointer(
  type: string,
  clientX: number,
  clientY = 100,
  extra: Record<string, unknown> = {},
) {
  return Object.assign(new Event(type, { cancelable: true }), {
    pointerId: 1,
    isPrimary: true,
    button: 0,
    clientX,
    clientY,
    ...extra,
  });
}

let row: FakeRow;
let onSwipe: ReturnType<typeof vi.fn<() => void>>;
let action: ReturnType<typeof swipe>;

/** Finger placed at x = 100, moved in steps, then lifted. */
function gesture(steps: [number, number][], end: "pointerup" | "pointercancel" = "pointerup") {
  row.dispatchEvent(pointer("pointerdown", 100));
  for (const [x, y] of steps) row.dispatchEvent(pointer("pointermove", x, y));
  row.dispatchEvent(pointer(end, steps.at(-1)?.[0] ?? 100));
}

/** Click that follows the gesture: `true` if it reaches the row. */
function click() {
  const e = new Event("click", { cancelable: true });
  row.dispatchEvent(e);
  return !e.defaultPrevented;
}

/** Width of the fake screen: `FakeRow` fills it. */
const SCREEN = 400;

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("window", { innerWidth: SCREEN });
  row = new FakeRow();
  onSwipe = vi.fn<() => void>();
  action = swipe(row as unknown as HTMLElement, { enabled: true, right: onSwipe });
});

afterEach(() => {
  action.destroy();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("swipe to the right (track row)", () => {
  it("triggers beyond the threshold (35% of the width), on release only", () => {
    row.dispatchEvent(pointer("pointerdown", 100));
    row.dispatchEvent(pointer("pointermove", 120));
    row.dispatchEvent(pointer("pointermove", 260));
    expect(row.classes.has("swipe-armed")).toBe(true);
    expect(row.captured).toBe(1);
    expect(onSwipe).not.toHaveBeenCalled();
    row.dispatchEvent(pointer("pointerup", 260));
    expect(onSwipe).toHaveBeenCalledOnce();
  });

  it("does not trigger below the threshold, and brings the row back", () => {
    gesture([
      [120, 100],
      [230, 100],
    ]);
    expect(onSwipe).not.toHaveBeenCalled();
    expect(row.classes.has("swipe-release")).toBe(true);
    expect(row.vars.get("--swipe-x")).toBe("0px");
    vi.runAllTimers();
    expect(row.classes.size).toBe(0);
    expect(row.vars.size).toBe(0);
  });

  it("keeps a minimal threshold on a narrow row", () => {
    action.destroy();
    row = new FakeRow(100);
    action = swipe(row as unknown as HTMLElement, { enabled: true, right: onSwipe });
    gesture([
      [120, 100],
      [190, 100],
    ]);
    expect(onSwipe).not.toHaveBeenCalled();
    gesture([
      [120, 100],
      [200, 100],
    ]);
    expect(onSwipe).toHaveBeenCalledOnce();
  });

  it("abandons a gesture that is not horizontal enough or goes left", () => {
    gesture([
      [110, 110],
      [400, 110],
    ]);
    gesture([
      [80, 100],
      [400, 100],
    ]);
    expect(onSwipe).not.toHaveBeenCalled();
    expect(row.classes.has("swiping")).toBe(false);
  });

  it("waits a few pixels before deciding the direction", () => {
    row.dispatchEvent(pointer("pointerdown", 100));
    row.dispatchEvent(pointer("pointermove", 105, 104));
    expect(row.classes.has("swiping")).toBe(false);
    row.dispatchEvent(pointer("pointermove", 140, 104));
    expect(row.classes.has("swiping")).toBe(true);
  });

  it("leaves the left edge to Android's Back", () => {
    row.dispatchEvent(pointer("pointerdown", 10));
    row.dispatchEvent(pointer("pointermove", 300));
    row.dispatchEvent(pointer("pointerup", 300));
    expect(onSwipe).not.toHaveBeenCalled();
  });

  it("ignores another finger or another button", () => {
    row.dispatchEvent(pointer("pointerdown", 100, 100, { button: 2 }));
    row.dispatchEvent(pointer("pointermove", 300));
    row.dispatchEvent(pointer("pointerup", 300));
    row.dispatchEvent(pointer("pointerdown", 100));
    row.dispatchEvent(pointer("pointermove", 300, 100, { pointerId: 2 }));
    row.dispatchEvent(pointer("pointerup", 300, 100, { pointerId: 2 }));
    expect(onSwipe).not.toHaveBeenCalled();
  });

  it("cancelled by the browser (scrolling): nothing triggers", () => {
    gesture(
      [
        [120, 100],
        [300, 100],
      ],
      "pointercancel",
    );
    expect(onSwipe).not.toHaveBeenCalled();
    expect(row.classes.has("swipe-release")).toBe(true);
  });

  it("swallows the click that follows a swipe, not the others", () => {
    gesture([
      [120, 100],
      [150, 100],
    ]);
    expect(click()).toBe(false);
    expect(click()).toBe(true);
    // Simple press: the click goes through.
    gesture([]);
    expect(click()).toBe(true);
  });

  it("the swallowed click does not outlive the release task", () => {
    gesture([
      [120, 100],
      [150, 100],
    ]);
    vi.runAllTimers();
    expect(click()).toBe(true);
  });

  it("disabled: ignores the gesture, and brings back a row being dragged", () => {
    row.dispatchEvent(pointer("pointerdown", 100));
    row.dispatchEvent(pointer("pointermove", 200));
    action.update({ enabled: false, right: onSwipe });
    expect(row.classes.has("swipe-release")).toBe(true);
    row.dispatchEvent(pointer("pointerup", 300));
    expect(onSwipe).not.toHaveBeenCalled();
    gesture([
      [120, 100],
      [300, 100],
    ]);
    expect(onSwipe).not.toHaveBeenCalled();
  });

  it("attaches listeners lazily only while enabled", () => {
    const disabledRow = new FakeRow();
    const addSpy = vi.spyOn(disabledRow, "addEventListener");
    const removeSpy = vi.spyOn(disabledRow, "removeEventListener");

    const lazy = swipe(disabledRow as unknown as HTMLElement, {
      enabled: false,
      right: onSwipe,
    });
    expect(addSpy).not.toHaveBeenCalled();

    lazy.update({ enabled: true, right: onSwipe });
    expect(addSpy).toHaveBeenCalledTimes(6);

    lazy.update({ enabled: false, right: onSwipe });
    expect(removeSpy).toHaveBeenCalledTimes(6);

    lazy.destroy();
    expect(removeSpy).toHaveBeenCalledTimes(6);
  });
});

describe("swipe to change track or close (#439)", () => {
  let left: ReturnType<typeof vi.fn<() => void>>;
  let down: ReturnType<typeof vi.fn<() => void>>;

  function use(options: Omit<SwipeOptions, "enabled">, node = new FakeRow()) {
    action.destroy();
    row = node;
    action = swipe(row as unknown as HTMLElement, { enabled: true, ...options });
  }

  /** Finger placed at `from`, moved to `to` in two steps, then lifted. */
  function drag(from: [number, number], to: [number, number], target?: object) {
    const start = pointer("pointerdown", ...from);
    if (target) Object.defineProperty(start, "target", { value: target });
    row.dispatchEvent(start);
    row.dispatchEvent(pointer("pointermove", (from[0] + to[0]) / 2, (from[1] + to[1]) / 2));
    row.dispatchEvent(pointer("pointermove", ...to));
    row.dispatchEvent(pointer("pointerup", ...to));
  }

  beforeEach(() => {
    left = vi.fn<() => void>();
    down = vi.fn<() => void>();
  });

  it("tells the left from the right", () => {
    use({ left, right: onSwipe });
    drag([300, 100], [100, 100]);
    expect(left).toHaveBeenCalledOnce();
    expect(onSwipe).not.toHaveBeenCalled();
    drag([100, 100], [300, 100]);
    expect(onSwipe).toHaveBeenCalledOnce();
    expect(left).toHaveBeenCalledOnce();
  });

  it("follows the finger to the left, and not past its start on the way back", () => {
    use({ left });
    row.dispatchEvent(pointer("pointerdown", 300));
    row.dispatchEvent(pointer("pointermove", 250));
    expect(row.vars.get("--swipe-x")).toBe("-50px");
    row.dispatchEvent(pointer("pointermove", 350));
    expect(row.vars.get("--swipe-x")).toBe("0px");
  });

  it("does not move without an action in that direction (no next track)", () => {
    use({ right: onSwipe });
    drag([300, 100], [100, 100]);
    expect(row.classes.size).toBe(0);
    expect(row.vars.size).toBe(0);
  });

  it("does nothing if the action goes away during the gesture", () => {
    use({ left });
    row.dispatchEvent(pointer("pointerdown", 300));
    row.dispatchEvent(pointer("pointermove", 100));
    action.update({ enabled: true });
    row.dispatchEvent(pointer("pointerup", 100));
    expect(left).not.toHaveBeenCalled();
    vi.runAllTimers();
    expect(row.vars.size).toBe(0);
  });

  it("leaves both screen edges to Android's Back, but not to a swipe down", () => {
    use({ left, right: onSwipe, down });
    drag([SCREEN - 10, 100], [150, 100]);
    drag([10, 100], [250, 100]);
    expect(left).not.toHaveBeenCalled();
    expect(onSwipe).not.toHaveBeenCalled();
    drag([10, 100], [10, 300]);
    expect(down).toHaveBeenCalledOnce();
  });

  it("down: a share of the height, and neither upwards nor at an angle", () => {
    use({ down }, new FakeRow(SCREEN, 800));
    drag([200, 100], [200, 215]);
    drag([200, 300], [200, 100]);
    drag([200, 100], [300, 250]);
    expect(down).not.toHaveBeenCalled();
    drag([200, 100], [210, 225]);
    expect(down).toHaveBeenCalledOnce();
  });

  it("ignores a drag that starts on a slider", () => {
    use({ left, right: onSwipe, down });
    const slider = { closest: (selector: string) => (selector.includes("range") ? {} : null) };
    drag([100, 100], [300, 100], slider);
    drag([200, 100], [200, 300], slider);
    expect(onSwipe).not.toHaveBeenCalled();
    expect(down).not.toHaveBeenCalled();
    drag([100, 100], [300, 100], { closest: () => null });
    expect(onSwipe).toHaveBeenCalledOnce();
  });

  it("through: acts at once, leaves on that side and comes back from the other", () => {
    use({ left, after: "through" });
    const places: string[] = [];
    const set = row.style.setProperty;
    row.style.setProperty = (name, value) => {
      if (name === "--swipe-x") places.push(value);
      return set(name, value);
    };
    drag([300, 100], [100, 100]);
    expect(left).toHaveBeenCalledOnce();
    vi.runAllTimers();
    expect(places.slice(-3)).toEqual([`${-SCREEN}px`, `${SCREEN}px`, "0px"]);
    expect(row.classes.size).toBe(0);
    expect(row.vars.size).toBe(0);
  });

  it("through: back from the same side when the same track is still there", () => {
    const places: string[] = [];
    const options: SwipeOptions = { enabled: true, right: onSwipe, after: "through", key: 1 };
    use(options);
    const set = row.style.setProperty;
    row.style.setProperty = (name, value) => {
      if (name === "--swipe-x") places.push(value);
      return set(name, value);
    };
    // Previous only restarted the track: `key` does not change.
    drag([100, 100], [300, 100]);
    vi.runAllTimers();
    expect(places.slice(-2)).toEqual([`${SCREEN}px`, "0px"]);
    expect(places).not.toContain(`${-SCREEN}px`);
    // Another track, known while the element is on its way out.
    onSwipe.mockImplementation(() => action.update({ ...options, key: 2 }));
    drag([100, 100], [300, 100]);
    vi.runAllTimers();
    expect(places.slice(-3)).toEqual([`${SCREEN}px`, `${-SCREEN}px`, "0px"]);
    expect(row.vars.size).toBe(0);
  });

  it("through: a new swipe takes over from the previous one", () => {
    use({ left, after: "through" });
    drag([300, 100], [100, 100]);
    row.dispatchEvent(pointer("pointerdown", 300));
    row.dispatchEvent(pointer("pointermove", 260));
    vi.runAllTimers();
    expect(row.vars.get("--swipe-x")).toBe("-40px");
    row.dispatchEvent(pointer("pointermove", 100));
    row.dispatchEvent(pointer("pointerup", 100));
    expect(left).toHaveBeenCalledTimes(2);
  });

  it("out: acts once out of sight, and nothing interrupts it", () => {
    use({ down, after: "out" }, new FakeRow(SCREEN, 800));
    drag([200, 100], [200, 300]);
    expect(row.vars.get("--swipe-y")).toBe("800px");
    expect(down).not.toHaveBeenCalled();
    drag([200, 100], [200, 300]);
    vi.runAllTimers();
    expect(down).toHaveBeenCalledOnce();
  });

  it("out: destroyed on its way, it does not act anymore", () => {
    use({ down, after: "out" }, new FakeRow(SCREEN, 800));
    drag([200, 100], [200, 300]);
    action.destroy();
    vi.runAllTimers();
    expect(down).not.toHaveBeenCalled();
  });

  it("reduced animations: acts at once", () => {
    use({ down, after: "out" }, new FakeRow(SCREEN, 800));
    row.ownerDocument.documentElement.dataset.motion = "reduced";
    drag([200, 100], [200, 300]);
    expect(down).toHaveBeenCalledOnce();
  });
});
