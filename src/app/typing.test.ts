import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { initKeyboard, Typing } from "./typing.svelte";

describe("typing with the on-screen keyboard", () => {
  let typing: Typing;
  /** What `KeyboardInset.kt` calls. */
  const keyboard = (height: number) => window.__seaglassKeyboard?.(height);

  beforeEach(() => {
    vi.stubGlobal("window", {});
    typing = new Typing();
    initKeyboard(typing);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("starts once the keyboard is open on a field", () => {
    expect(typing.active).toBe(false);
    typing.focused = true;
    expect(typing.active).toBe(false);
    keyboard(320);
    expect(typing.active).toBe(true);
  });

  it("stops when Back closes the keyboard, the field keeping the focus (#325)", () => {
    typing.focused = true;
    keyboard(320);
    keyboard(0);
    expect(typing.focused).toBe(true);
    expect(typing.active).toBe(false);
  });

  it("starts again when the keyboard reopens on the same field", () => {
    typing.focused = true;
    keyboard(320);
    keyboard(0);
    keyboard(320);
    expect(typing.active).toBe(true);
  });

  it("stops as soon as the field loses the focus, before the keyboard is gone", () => {
    typing.focused = true;
    keyboard(320);
    typing.focused = false;
    expect(typing.active).toBe(false);
  });

  it("never starts with a hardware keyboard", () => {
    typing.focused = true;
    keyboard(0);
    expect(typing.active).toBe(false);
  });
});
