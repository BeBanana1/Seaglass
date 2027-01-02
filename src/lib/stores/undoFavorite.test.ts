// "Undo" of a favorite or of a "Save for later" item puts it back: it is not a toggle (#426).

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LikedIds, LikeTarget } from "../ipc";

const mocks = vi.hoisted(() => ({
  likes: vi.fn(),
  laterIds: vi.fn(),
  setLiked: vi.fn(),
  setSavedForLater: vi.fn(),
}));
const sent = vi.hoisted(() => ({
  likes: (_: LikedIds) => {},
  later: (_: LikedIds) => {},
}));

vi.mock("../ipc", () => ({
  commands: mocks,
  events: {
    onLikes: async (apply: (ids: LikedIds) => void) => (sent.likes = apply),
    onLater: async (apply: (ids: LikedIds) => void) => (sent.later = apply),
  },
}));

const favorites = await import("./likes.svelte");
const saved = await import("./later.svelte");
const { toasts } = await import("./toasts.svelte");

await favorites.initLikes();
await saved.initLater();

const target: LikeTarget = { kind: "track", id: 1 };
const ids = (...tracks: number[]): LikedIds => ({
  tracks,
  albums: [],
  artists: [],
  playlists: [],
  mixes: [],
});

const stores = [
  {
    name: "favorites",
    write: mocks.setLiked,
    event: (list: LikedIds) => sent.likes(list),
    toggle: favorites.toggleFavorite,
    has: favorites.isFavorite,
    clear: favorites.clearLikes,
  },
  {
    name: "Save for later",
    write: mocks.setSavedForLater,
    event: (list: LikedIds) => sent.later(list),
    toggle: saved.toggleLater,
    has: saved.isSavedForLater,
    clear: saved.clearLater,
  },
];

describe.each(stores)("undo of a removal: $name", ({ write, event, toggle, has, clear }) => {
  /** The backend confirms with an event, then answers. */
  const confirm = async (_: LikeTarget, on: boolean) => event(on ? ids(1) : ids());

  async function removed() {
    await toggle(target);
    expect(has(target)).toBe(false);
    const undo = toasts.items.find((toast) => toast.action)!.action!;
    toasts.items = [];
    return undo;
  }

  beforeEach(() => {
    vi.resetAllMocks();
    clear();
    toasts.items = [];
    event(ids(1));
    write.mockImplementation(confirm);
  });

  it("puts it back", async () => {
    (await removed())();
    await vi.waitFor(() => expect(has(target)).toBe(true));
    expect(write).toHaveBeenLastCalledWith(target, true);
  });

  it("does nothing when it is already back", async () => {
    const undo = await removed();
    await toggle(target);
    expect(has(target)).toBe(true);
    undo();
    await new Promise((resolve) => setTimeout(resolve));
    expect(write).toHaveBeenCalledTimes(2);
    expect(has(target)).toBe(true);
  });

  it.each([true, false])("waits for the change being sent (goes through: %s)", async (works) => {
    const undo = await removed();
    let answer = () => {};
    write.mockImplementationOnce(async (_: LikeTarget, on: boolean) => {
      await new Promise<void>((resolve) => (answer = resolve));
      if (!works) throw "offline";
      return confirm(target, on);
    });
    const adding = toggle(target);
    undo();
    expect(write).toHaveBeenCalledTimes(2);
    answer();
    await adding;
    await vi.waitFor(() => expect(has(target)).toBe(true));
    // Already back if it went through, asked again otherwise.
    expect(write).toHaveBeenCalledTimes(works ? 2 : 3);
  });

  it.each([true, false])("says nothing once signed out (goes through: %s, #540)", async (works) => {
    write.mockImplementationOnce(async () => {
      clear();
      if (!works) throw "offline";
    });
    await toggle(target);
    expect(toasts.items).toEqual([]);
  });

  it("does not reach the next account", async () => {
    const undo = await removed();
    clear();
    undo();
    await new Promise((resolve) => setTimeout(resolve));
    expect(write).toHaveBeenCalledOnce();
  });
});
