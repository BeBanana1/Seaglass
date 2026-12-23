import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryCounts, LikedIds } from "../ipc";

const mocks = vi.hoisted(() => ({
  libraryCounts: vi.fn(),
  likes: vi.fn(),
  laterIds: vi.fn(),
  libraryMixes: vi.fn(),
  libraryAlbums: vi.fn(),
  cachedLibrary: vi.fn(),
}));

vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { clearLibraryCounts, loadLibraryCounts, tabCount } = await import("./libraryCounts.svelte");
const { clearLibrary, loadLibrary } = await import("./library.svelte");
const { clearLikes, loadLikes } = await import("./likes.svelte");
const { clearLater, loadLater } = await import("./later.svelte");

const ids = (over: Partial<LikedIds>): LikedIds => ({
  tracks: [],
  albums: [],
  artists: [],
  playlists: [],
  mixes: [],
  ...over,
});
const of = (count: number, truncated = false) => ({ count, truncated });
const SAVED: LibraryCounts = {
  tracks: of(10_000, true),
  albums: of(115),
  artists: null,
  playlists: of(2),
};

describe("tabCount", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    clearLibraryCounts();
    clearLibrary();
    clearLikes();
    clearLater();
  });

  it("gives the size of the saved copies before any tab is opened", async () => {
    expect(tabCount("albums")).toBeNull();
    mocks.libraryCounts.mockResolvedValue(SAVED);
    await loadLibraryCounts();
    expect(tabCount("albums")).toEqual(of(115));
    expect(tabCount("tracks")).toEqual(of(10_000, true));
    expect(tabCount("playlists")).toEqual(of(2));
    expect(tabCount("artists")).toBeNull();
    // Not known yet is not 0.
    expect(tabCount("mixes")).toBeNull();
    expect(tabCount("later")).toBeNull();
  });

  it("prefers the ids loaded at sign-in where they match the list", async () => {
    mocks.libraryCounts.mockResolvedValue(SAVED);
    mocks.likes.mockResolvedValue(
      ids({ tracks: [1, 2], albums: [1], playlists: ["a"], mixes: ["m", "n"] }),
    );
    mocks.laterIds.mockResolvedValue(
      ids({ tracks: [1], albums: [2], artists: [3], playlists: ["p"] }),
    );
    await Promise.all([loadLibraryCounts(), loadLikes(), loadLater()]);
    expect(tabCount("albums")).toEqual(of(1));
    expect(tabCount("artists")).toEqual(of(0));
    expect(tabCount("mixes")).toEqual(of(2));
    expect(tabCount("later")).toEqual(of(4));
    // Unavailable tracks and the account's own playlists: the copies stay the reference.
    expect(tabCount("tracks")).toEqual(of(10_000, true));
    expect(tabCount("playlists")).toEqual(of(2));
  });

  it("counts the list itself once its tab was opened", async () => {
    mocks.likes.mockResolvedValue(ids({ mixes: ["m", "n"] }));
    mocks.libraryMixes.mockResolvedValue([{ id: "m" }]);
    await loadLikes();
    await loadLibrary("mixes");
    expect(tabCount("mixes")).toEqual(of(1));
  });

  it("ignores an answer that comes after the sign-out", async () => {
    let answer: (counts: LibraryCounts) => void = () => {};
    mocks.libraryCounts.mockReturnValue(new Promise((r) => (answer = r)));
    const loading = loadLibraryCounts();
    clearLibraryCounts();
    answer(SAVED);
    await loading;
    expect(tabCount("albums")).toBeNull();
  });
});
