import { describe, expect, it } from "vitest";
import { arrowSeek } from "./arrowSeek";

const key = (name: string, modifiers = {}) => ({
  key: name,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  ...modifiers,
});

describe("arrowSeek", () => {
  it("moves by 5 s either way", () => {
    expect(arrowSeek(key("ArrowRight"), 60, 200)).toBe(65);
    expect(arrowSeek(key("ArrowUp"), 60, 200)).toBe(65);
    expect(arrowSeek(key("ArrowLeft"), 60, 200)).toBe(55);
    expect(arrowSeek(key("ArrowDown"), 60, 200)).toBe(55);
  });

  it("stays within the track", () => {
    expect(arrowSeek(key("ArrowLeft"), 2, 200)).toBe(0);
    expect(arrowSeek(key("ArrowRight"), 198, 200)).toBe(200);
  });

  it("leaves the other keys and the shortcuts alone", () => {
    for (const name of ["PageUp", "Home", "End", " ", "a"]) {
      expect(arrowSeek(key(name), 60, 200)).toBeNull();
    }
    for (const modifier of ["altKey", "ctrlKey", "metaKey", "shiftKey"]) {
      expect(arrowSeek(key("ArrowUp", { [modifier]: true }), 60, 200)).toBeNull();
    }
  });
});
