import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { closeMenu, menu, menuWindowResized, openMenu } from "./menu.svelte";

describe("context menu and window resizes", () => {
  const size = (width: number, height: number) => {
    vi.stubGlobal("innerWidth", width);
    vi.stubGlobal("innerHeight", height);
  };
  const open = () => openMenu({ x: 0, y: 0, entries: [], from: null });

  beforeEach(() => size(360, 800));

  afterEach(() => {
    closeMenu();
    vi.unstubAllGlobals();
  });

  it("stays open when the keyboard goes away, the window keeping its size (#334)", () => {
    open();
    menuWindowResized();
    expect(menu.open).not.toBeNull();
  });

  it.each([
    ["a rotation", 800, 360],
    ["a new width", 500, 800],
    ["a new height", 360, 500],
  ])("closes on %s", (_change, width, height) => {
    open();
    size(width, height);
    menuWindowResized();
    expect(menu.open).toBeNull();
  });

  it("compares with the size at the last opening", () => {
    open();
    closeMenu();
    size(800, 360);
    open();
    menuWindowResized();
    expect(menu.open).not.toBeNull();
  });

  it("opens where there is no window, as in the tests of other modules", () => {
    vi.unstubAllGlobals();
    open();
    expect(menu.open).not.toBeNull();
  });
});
