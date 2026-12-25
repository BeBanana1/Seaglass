import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ScrollMemory, type Scroller } from "./scrollMemory";

/** `<main>`: clamps `scrollTop` like the browser. */
class FakeMain extends EventTarget {
  clientHeight = 600;
  #top = 0;
  constructor(public scrollHeight: number) {
    super();
  }
  get scrollTop() {
    return Math.min(this.#top, Math.max(0, this.scrollHeight - this.clientHeight));
  }
  set scrollTop(top: number) {
    this.#top = Math.min(top, Math.max(0, this.scrollHeight - this.clientHeight));
  }
}
const fake = (height: number) => new FakeMain(height) as FakeMain & Scroller;

let frames: (() => void)[] = [];
let now = 0;
function frame() {
  now += 16;
  const run = frames;
  frames = [];
  run.forEach((f) => f());
}

beforeEach(() => {
  frames = [];
  now = 0;
  vi.stubGlobal("requestAnimationFrame", (f: () => void) => frames.push(f));
  vi.spyOn(performance, "now").mockImplementation(() => now);
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const home = { name: "home" };
const album = { name: "album" };

describe("ScrollMemory", () => {
  it("restores a page left by going forward, and opens a new one at the top", () => {
    const main = fake(3000);
    const memory = new ScrollMemory();
    memory.enter(home, main);
    main.scrollTop = 500;
    memory.leave(main.scrollTop);
    memory.enter(album, main);
    expect(main.scrollTop).toBe(0);
    main.scrollTop = 900;
    memory.leave(main.scrollTop);
    memory.enter(home, main);
    expect(main.scrollTop).toBe(500);
    // The same album opened again from a link: another entry.
    memory.leave(main.scrollTop);
    memory.enter({ ...album }, main);
    expect(main.scrollTop).toBe(0);
  });

  function backToLongPage() {
    const main = fake(3000);
    const memory = new ScrollMemory();
    memory.enter(home, main);
    main.scrollTop = 2000;
    memory.leave(main.scrollTop);
    memory.enter(album, main);
    memory.leave(0);
    main.scrollHeight = 700;
    memory.enter(home, main);
    return { main, memory };
  }

  it("waits for a page that is still loading", () => {
    const { main } = backToLongPage();
    expect(main.scrollTop).toBe(100);
    frame();
    main.scrollHeight = 2700;
    frame();
    expect(main.scrollTop).toBe(2000);
    expect(frames).toHaveLength(0);
  });

  it("stops as soon as the user scrolls", () => {
    const { main } = backToLongPage();
    main.dispatchEvent(new Event("wheel"));
    main.scrollHeight = 2700;
    main.scrollTop = 40;
    frame();
    expect(main.scrollTop).toBe(40);
  });

  it("gives up on a page that got shorter", () => {
    backToLongPage();
    for (let i = 0; i < 400; i++) frame();
    expect(frames).toHaveLength(0);
  });

  it("keeps the position of a page left before it was restored", () => {
    const { main, memory } = backToLongPage();
    memory.leave(main.scrollTop);
    memory.enter(album, main);
    main.scrollHeight = 3000;
    memory.leave(0);
    memory.enter(home, main);
    expect(main.scrollTop).toBe(2000);
  });
});
