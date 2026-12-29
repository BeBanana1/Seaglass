import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { Shell } from "./shell.svelte";
import { stackDialog } from "../lib/modal";
import { current, go, resetNav } from "../lib/stores/nav.svelte";
import { canClose, closeTop } from "./back";

const shell = () =>
  ({ driveOpen: false, nowPlayingOpen: false, signedIn: true, closeNowPlaying() {} }) as Shell;

/** A dialog as `use:modal` stacks it: `steps` presses to leave it. */
function open(name: string, steps = 1) {
  const close = stackDialog(() => {
    left.push(name);
    if (--steps === 0) close();
  });
  closers.push(close);
}
let left: string[] = [];
let closers: (() => void)[] = [];

describe("Android Back over a dialog (#416)", () => {
  beforeEach(() => {
    left = [];
    closers = [];
    resetNav();
    go({ name: "stats" });
  });
  afterEach(() => closers.forEach((close) => close()));

  it("closes the dialog, then leaves the page", () => {
    const s = shell();
    open("editor");
    closeTop(s);
    expect(left).toEqual(["editor"]);
    expect(current().name).toBe("stats");
    closeTop(s);
    expect(left).toEqual(["editor"]);
    expect(current().name).toBe("home");
  });

  it("closes the last one opened first", () => {
    const s = shell();
    open("info");
    open("picker");
    closeTop(s);
    closeTop(s);
    expect(left).toEqual(["picker", "info"]);
    expect(current().name).toBe("stats");
  });

  it("stays on the page while a dialog leaves one of its steps, or refuses", () => {
    const s = shell();
    open("editor", 2);
    closeTop(s);
    closeTop(s);
    expect(left).toEqual(["editor", "editor"]);
    expect(current().name).toBe("stats");
  });

  it("closes a dialog on the home page rather than leaving the app", () => {
    resetNav();
    const s = shell();
    expect(canClose(s)).toBe(false);
    open("jam");
    expect(canClose(s)).toBe(true);
    closeTop(s);
    expect(canClose(s)).toBe(false);
  });

  it("closes the dialog before the view it was opened from", () => {
    const s = shell();
    s.nowPlayingOpen = true;
    s.driveOpen = true;
    open("jam");
    closeTop(s);
    expect(left).toEqual(["jam"]);
    expect(s.driveOpen && s.nowPlayingOpen).toBe(true);
  });

  it("closes Now playing before the driving screen under it (#460)", () => {
    const s = shell();
    s.driveOpen = true;
    s.nowPlayingOpen = true;
    s.closeNowPlaying = () => (s.nowPlayingOpen = false);
    closeTop(s);
    expect([s.nowPlayingOpen, s.driveOpen]).toEqual([false, true]);
    closeTop(s);
    expect(s.driveOpen).toBe(false);
    expect(current().name).toBe("stats");
  });
});
