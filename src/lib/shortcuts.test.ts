import { describe, expect, it } from "vitest";
import { pressed, shortcutLabel } from "./shortcuts";

const keys = (key: string, mods: ("ctrl" | "alt" | "shift" | "meta")[] = []) => ({
  key,
  ctrlKey: mods.includes("ctrl"),
  altKey: mods.includes("alt"),
  shiftKey: mods.includes("shift"),
  metaKey: mods.includes("meta"),
});

describe("pressed", () => {
  it("uses Ctrl on Windows and Linux", () => {
    expect(pressed(keys("k", ["ctrl"]), false)).toBe("palette");
    expect(pressed(keys(",", ["ctrl"]), false)).toBe("settings");
    expect(pressed(keys("+", ["ctrl", "shift"]), false)).toBe("zoomIn");
    expect(pressed(keys("M", ["ctrl"]), false)).toBe("mini");
    expect(pressed(keys("ArrowUp", ["ctrl"]), false)).toBe("volumeUp");
    expect(pressed(keys("ArrowLeft", ["alt"]), false)).toBe("back");
    expect(pressed(keys("F11"), false)).toBe("fullscreen");
  });

  it("leaves the Windows key alone", () => {
    expect(pressed(keys("k", ["meta"]), false)).toBeNull();
    expect(pressed(keys("ArrowLeft", ["meta"]), false)).toBeNull();
  });

  it("uses ⌘ on macOS", () => {
    expect(pressed(keys("k", ["meta"]), true)).toBe("palette");
    expect(pressed(keys("=", ["meta"]), true)).toBe("zoomIn");
    expect(pressed(keys("ArrowDown", ["meta"]), true)).toBe("volumeDown");
    expect(pressed(keys("ArrowRight", ["meta"]), true)).toBe("forward");
    expect(pressed(keys("k", ["ctrl"]), true)).toBeNull();
  });

  it("leaves macOS its own keys", () => {
    // Minimize the window, move by a word, show the desktop.
    expect(pressed(keys("m", ["meta"]), true)).toBeNull();
    expect(pressed(keys("ArrowLeft", ["alt"]), true)).toBeNull();
    expect(pressed(keys("F11"), true)).toBeNull();
    expect(pressed(keys("M", ["meta", "shift"]), true)).toBe("mini");
  });

  it("needs a modifier", () => {
    expect(pressed(keys("k"), false)).toBeNull();
    expect(pressed(keys("ArrowLeft"), true)).toBeNull();
    expect(pressed(keys("constructor", ["ctrl"]), false)).toBeNull();
  });

  it("leaves the same key with one more modifier to others (#460)", () => {
    // The default global shortcuts of the volume, and AltGr on Windows.
    expect(pressed(keys("ArrowUp", ["ctrl", "alt"]), false)).toBeNull();
    expect(pressed(keys("ArrowLeft", ["ctrl", "alt"]), false)).toBeNull();
    expect(pressed(keys("ArrowUp", ["ctrl", "shift"]), false)).toBeNull();
    expect(pressed(keys("ArrowLeft", ["alt", "shift"]), false)).toBeNull();
    expect(pressed(keys("A", ["ctrl", "shift"]), false)).toBeNull();
    expect(pressed(keys("K", ["ctrl", "shift"]), false)).toBeNull();
    expect(pressed(keys("M", ["ctrl", "shift"]), false)).toBeNull();
    expect(pressed(keys("ArrowLeft", ["meta", "shift"]), true)).toBeNull();
    expect(pressed(keys("m", ["meta", "ctrl", "shift"]), true)).toBeNull();
  });

  it("accepts Shift for what some layouts only write with it", () => {
    expect(pressed(keys("0", ["ctrl", "shift"]), false)).toBe("zoomReset");
    expect(pressed(keys("+", ["meta", "shift"]), true)).toBe("zoomIn");
  });
});

describe("shortcutLabel", () => {
  it("writes the keys as each system does", () => {
    expect(shortcutLabel("palette", false)).toBe("Ctrl+K");
    expect(shortcutLabel("palette", true)).toBe("⌘K");
    expect(shortcutLabel("fullscreen", true)).toBe("⌃⌘F");
  });
});
