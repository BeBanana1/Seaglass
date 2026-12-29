import { beforeEach, describe, expect, it, vi } from "vitest";
import { ArrowSeek } from "./arrowSeek";

const key = (name: string, more = {}) => ({
  key: name,
  repeat: false,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  preventDefault: vi.fn(),
  ...more,
});

const RIGHT = key("ArrowRight");
const HELD = key("ArrowRight", { repeat: true });
const at = (position: number, track = 1) => ({ position, duration: 200, track });

describe("ArrowSeek", () => {
  let arrows: ArrowSeek;
  beforeEach(() => (arrows = new ArrowSeek()));

  it("moves by 5 s either way", () => {
    for (const [name, to] of [
      ["ArrowRight", 65],
      ["ArrowUp", 65],
      ["ArrowLeft", 55],
      ["ArrowDown", 55],
    ] as const) {
      const e = key(name);
      expect(new ArrowSeek().press(e, at(60), 0)).toBe(to);
      expect(e.preventDefault).toHaveBeenCalled();
    }
  });

  it("stays within the track", () => {
    expect(new ArrowSeek().press(key("ArrowLeft"), at(2), 0)).toBe(0);
    expect(new ArrowSeek().press(RIGHT, at(198), 0)).toBe(200);
  });

  it("leaves the other keys and the shortcuts alone", () => {
    const others = ["PageUp", "Home", "End", " ", "a"].map((name) => key(name));
    const shortcuts = ["altKey", "ctrlKey", "metaKey", "shiftKey"].map((modifier) =>
      key("ArrowUp", { [modifier]: true }),
    );
    for (const e of [...others, ...shortcuts]) {
      expect(arrows.press(e, at(60), 0)).toBeNull();
      expect(e.preventDefault).not.toHaveBeenCalled();
    }
    expect(arrows.held).toBe(false);
  });

  it("seeks once, when the key held is released", () => {
    arrows.press(RIGHT, at(60), 0);
    arrows.press(HELD, at(60.5), 500);
    expect(arrows.press(HELD, at(60.6), 530)).toBe(75);
    // Another key let go meanwhile.
    expect(arrows.release(key("a"), 1, 540)).toBeNull();
    expect(arrows.held).toBe(true);
    expect(arrows.release(RIGHT, 1, 560)).toBe(75);
    expect(arrows.held).toBe(false);
    expect(arrows.release(RIGHT, 1, 570)).toBeNull();
  });

  it("adds up quick presses, counted from the seek", () => {
    arrows.press(RIGHT, at(60), 0);
    arrows.release(RIGHT, 1, 450);
    // The new position is not back yet.
    expect(arrows.press(RIGHT, at(60.6), 650)).toBe(70);
    arrows.release(RIGHT, 1, 700);
    expect(arrows.press(RIGHT, at(72), 1500)).toBe(77);
  });

  it("does not take a position over to the next track", () => {
    arrows.press(RIGHT, at(190), 0);
    expect(arrows.release(RIGHT, 2, 100)).toBeNull();

    arrows.press(RIGHT, at(190), 200);
    expect(arrows.press(HELD, at(0, 2), 300), "still held").toBeNull();
    expect(arrows.release(RIGHT, 2, 400)).toBeNull();
    expect(arrows.press(RIGHT, at(1, 2), 500)).toBe(6);
  });

  it("seeks when the bar loses the focus with the key held", () => {
    expect(arrows.leave(1, 0)).toBeNull();
    arrows.press(RIGHT, at(60), 0);
    expect(arrows.leave(1, 100)).toBe(65);
    expect(arrows.release(RIGHT, 1, 200)).toBeNull();
  });

  it("starts from the position shown after another move", () => {
    arrows.press(RIGHT, at(60), 0);
    arrows.release(RIGHT, 1, 50);
    arrows.forget();
    expect(arrows.press(RIGHT, at(150), 100)).toBe(155);
  });
});
