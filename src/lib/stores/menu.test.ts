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

  it("closes on a rotation or a new height", () => {
    open();
    size(800, 360);
    menuWindowResized();
    expect(menu.open).toBeNull();

    open();
    size(800, 500);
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
});
