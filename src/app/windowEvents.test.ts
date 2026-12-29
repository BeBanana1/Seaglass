import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Shell } from "./shell.svelte";

const mocks = vi.hoisted(() => ({ setFullscreen: vi.fn() }));

vi.mock("../lib/ipc", async (original) => ({
  ...(await original<typeof import("../lib/ipc")>()),
  commands: mocks,
}));
// Pages: only the actions that open them matter here.
vi.mock("../views/Search.svelte", () => ({ clearSearchCache: () => {} }));

const { onEscape } = await import("./windowEvents");
const { stackDialog } = await import("../lib/modal");
const { closeMenu, menu, openMenu } = await import("../lib/stores/menu.svelte");
const { appWindow } = await import("../lib/stores/window.svelte");
const { selection } = await import("../lib/stores/selection.svelte");

const track = { id: 1 } as ReturnType<typeof selection.tracks>[number];

describe("Esc closes what is on top (#460)", () => {
  let shell: Shell;
  let closers: (() => void)[] = [];

  beforeEach(() => {
    vi.stubGlobal("innerWidth", 1280);
    vi.stubGlobal("innerHeight", 800);
    mocks.setFullscreen.mockImplementation(async (on: boolean) => on);
    shell = { driveOpen: true, nowPlayingOpen: true, signedIn: true } as Shell;
    appWindow.fullscreen = true;
    selection.toggle({ tracks: () => [track] }, track.id);
  });

  afterEach(() => {
    closers.forEach((close) => close());
    closers = [];
    closeMenu();
    selection.clear();
    vi.unstubAllGlobals();
  });

  /** What is still there, from the top to the bottom. */
  const open = () => [
    menu.open !== null,
    appWindow.fullscreen,
    shell.nowPlayingOpen,
    shell.driveOpen,
    selection.count > 0,
  ];

  it("one at a time, from the menu to the selection", async () => {
    const dismissed = vi.fn(() => close());
    const close = stackDialog(dismissed);
    closers.push(close);
    openMenu({ x: 0, y: 0, entries: [], from: null });

    onEscape(shell);
    expect(open()).toEqual([false, true, true, true, true]);
    expect(dismissed).not.toHaveBeenCalled();

    onEscape(shell);
    expect(open()).toEqual([false, true, true, true, true]);
    expect(dismissed).toHaveBeenCalledTimes(1);

    onEscape(shell);
    await vi.waitFor(() => expect(open()).toEqual([false, false, true, true, true]));
    onEscape(shell);
    expect(open()).toEqual([false, false, false, true, true]);
    onEscape(shell);
    expect(open()).toEqual([false, false, false, false, true]);
    onEscape(shell);
    expect(open()).toEqual([false, false, false, false, false]);
    expect(dismissed).toHaveBeenCalledTimes(1);
  });

  it("nothing under a dialog that refuses, while it is busy", () => {
    const refuses = vi.fn();
    closers.push(stackDialog(refuses));
    onEscape(shell);
    onEscape(shell);
    expect(refuses).toHaveBeenCalledTimes(2);
    expect(open()).toEqual([false, true, true, true, true]);
  });
});
