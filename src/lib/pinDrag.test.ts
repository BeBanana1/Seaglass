import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Pin } from "./ipc";

const mocks = vi.hoisted(() => ({ uiSettings: vi.fn(), setPins: vi.fn() }));
vi.mock("./ipc", () => ({ commands: mocks, events: {} }));

const { PinDrag } = await import("./pinDrag.svelte");
const { toasts } = await import("./stores/toasts.svelte");
const { togglePin, ui } = await import("./stores/ui.svelte");

const a: Pin = { kind: "album", id: 1, title: "A" };
const b: Pin = { kind: "mix", id: "b", title: "B" };
const c: Pin = { kind: "likedTracks" };
const other: Pin = { kind: "album", id: 9, title: "Other" };

const event = (fields: object = {}) =>
  ({ preventDefault: vi.fn(), dataTransfer: null, ...fields }) as unknown as DragEvent;

/** Rows of the pins, 20 px high from 0. */
const rows = () =>
  ui.settings.pins.map((_, i) => ({
    getBoundingClientRect: () => ({ top: i * 20, height: 20 }),
  })) as unknown as Element[];

/** `pin` once its drag has started, held at `y` over the list. */
function held(pin: Pin, y: number) {
  const drag = new PinDrag();
  drag.dragstart(event(), pin);
  vi.runAllTimers();
  const e = event({ clientY: y });
  drag.dragover(e, rows());
  return { drag, allowed: vi.mocked(e.preventDefault).mock.calls.length > 0 };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  mocks.uiSettings.mockImplementation(async () => ui.settings);
  mocks.setPins.mockImplementation(async (pins: Pin[]) => pins);
  toasts.items = [];
  ui.settings = { ...ui.settings, pins: [a, b, c] };
});
afterEach(() => vi.useRealTimers());

describe("PinDrag", () => {
  it("pins what comes from elsewhere at the place shown", async () => {
    const { drag, allowed } = held(other, 25);
    expect(allowed).toBe(true);
    expect([0, 1, 2, 3].filter((slot) => drag.marker(slot))).toEqual([1]);
    await drag.drop(event());
    expect(ui.settings.pins).toEqual([a, other, b, c]);
    expect([drag.pin, drag.slot]).toEqual([null, null]);
  });

  it.each([
    [-10, [other, a, b, c]],
    [500, [a, b, c, other]],
  ])("goes to the nearest end past the rows: y = %i", async (y, pins) => {
    await held(other, y).drag.drop(event());
    expect(ui.settings.pins).toEqual(pins);
  });

  it("pins the first one where there is no row", async () => {
    ui.settings = { ...ui.settings, pins: [] };
    const { drag } = held(other, 10);
    expect(drag.slot).toBe(0);
    await drag.drop(event());
    expect(ui.settings.pins).toEqual([other]);
  });

  it("moves a pin, up or down", async () => {
    await held(c, 5).drag.drop(event());
    expect(ui.settings.pins).toEqual([c, a, b]);
    await held(c, 35).drag.drop(event());
    expect(ui.settings.pins).toEqual([a, c, b]);
  });

  it("moves what is pinned already, dragged from a card", async () => {
    const { drag } = held({ ...a, title: "A (Deluxe)" }, 500);
    expect(drag.from).toBe(0);
    await drag.drop(event());
    expect(ui.settings.pins).toEqual([b, c, a]);
  });

  it("shows and saves nothing around the pin's own place", async () => {
    for (const y of [15, 25, 29, 31, 45]) {
      const { drag } = held(b, y);
      expect([1, 2].some((slot) => drag.marker(slot))).toBe(false);
      await drag.drop(event());
    }
    expect(mocks.setPins).not.toHaveBeenCalled();
  });

  it("stays in its place while the pin after it leaves", async () => {
    const { drag } = held(a, 25);
    expect(drag.slot).toBe(1);
    await Promise.all([togglePin(b), drag.drop(event())]);
    expect(ui.settings.pins).toEqual([a, c]);
  });

  it("leaves the page alone until the drag has started", () => {
    const drag = new PinDrag();
    drag.dragstart(event(), other);
    expect(drag.pin).toBeNull();
    vi.runAllTimers();
    expect(drag.pin).toEqual(other);
  });

  it("does not start once it is over", () => {
    const drag = new PinDrag();
    drag.dragstart(event(), other);
    drag.end();
    vi.runAllTimers();
    expect(drag.pin).toBeNull();
  });

  it("forgets the place when the list is left, not when it goes through its rows", async () => {
    const { drag } = held(other, 25);
    const leaving = (inside: boolean) =>
      event({ currentTarget: { contains: () => inside }, relatedTarget: {} });
    drag.dragleave(leaving(true));
    expect(drag.slot).toBe(1);
    drag.dragleave(leaving(false));
    expect(drag.slot).toBeNull();
    await drag.drop(event());
    expect(mocks.setPins).not.toHaveBeenCalled();
  });

  it("ignores what is not for it, a track of the queue", async () => {
    const drag = new PinDrag();
    const e = event({ clientY: 25 });
    drag.dragover(e, rows());
    await drag.drop(e);
    expect(e.preventDefault).not.toHaveBeenCalled();
    expect(mocks.setPins).not.toHaveBeenCalled();
  });

  it("says why a pin is refused", async () => {
    mocks.setPins.mockRejectedValueOnce("too many pins");
    await held(other, 25).drag.drop(event());
    expect(toasts.items).toMatchObject([{ level: "error", message: "too many pins" }]);
    expect(ui.settings.pins).toEqual([a, b, c]);
  });
});
