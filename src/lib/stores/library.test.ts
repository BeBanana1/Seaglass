import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryList, TrackEntry } from "../ipc";
import { entry } from "../testing/tracks";

const mocks = vi.hoisted(() => ({
  cachedLibrary: vi.fn(),
  libraryTracks: vi.fn(),
}));

vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { clearLibrary, library, loadLibrary } = await import("./library.svelte");

const list = (...items: TrackEntry[]): LibraryList<TrackEntry> => ({
  items: structuredClone(items),
  truncated: false,
  total: items.length,
  revision: null,
});

describe("loadLibrary", () => {
  const [a, b] = [entry({ title: "Alpha" }), entry({ title: "Beta" })];

  beforeEach(() => {
    vi.resetAllMocks();
    clearLibrary();
  });

  it("keeps the saved copy on screen when the list read again is the same (#308)", async () => {
    const saved = list(a, b);
    mocks.cachedLibrary.mockResolvedValue(saved);
    mocks.libraryTracks.mockResolvedValue(list(a, b));
    await loadLibrary("tracks");
    expect(library.tracks.items).toBe(saved.items);
    expect(library.tracks.loading).toBe(false);
  });

  it("asks only whether the saved copy changed when it has a revision (#309)", async () => {
    const saved = { ...list(a, b), revision: "1000:etag" };
    mocks.cachedLibrary.mockResolvedValue(saved);
    mocks.libraryTracks.mockResolvedValue(null);
    await loadLibrary("tracks");
    expect(mocks.libraryTracks).toHaveBeenCalledWith("1000:etag");
    expect(library.tracks.items).toBe(saved.items);
    expect(library.tracks.total).toBe(2);
    expect(library.tracks.loading).toBe(false);
    // "Refresh" reads the whole list: it also brings what the revision does not cover.
    const fresh = list(b);
    mocks.libraryTracks.mockResolvedValue(fresh);
    await loadLibrary("tracks", true);
    expect(mocks.libraryTracks).toHaveBeenLastCalledWith(null);
    expect(library.tracks.items).toBe(fresh.items);
  });

  it("reads the whole list on a refresh, even with only a saved copy to show (#309)", async () => {
    const saved = { ...list(a, b), revision: "1000:etag" };
    mocks.cachedLibrary.mockResolvedValue(saved);
    const fresh = list(b);
    mocks.libraryTracks.mockResolvedValue(fresh);
    await loadLibrary("tracks", true);
    expect(mocks.libraryTracks).toHaveBeenCalledExactlyOnceWith(null);
    expect(library.tracks.items).toBe(fresh.items);
  });

  it("reads the list again at the next visit when only the copy could be shown (#310)", async () => {
    const saved = list(a, b);
    mocks.cachedLibrary.mockResolvedValue(saved);
    mocks.libraryTracks.mockRejectedValueOnce("offline");
    await loadLibrary("tracks");
    expect(library.tracks.items).toBe(saved.items);
    const fresh = list(b);
    mocks.libraryTracks.mockResolvedValue(fresh);
    await loadLibrary("tracks");
    expect(library.tracks.items).toBe(fresh.items);
    await loadLibrary("tracks");
    expect(mocks.libraryTracks).toHaveBeenCalledTimes(2);
  });

  it("replaces it when something changed, and keeps it after an error", async () => {
    mocks.cachedLibrary.mockResolvedValue(list(a, b));
    const fresh = list(b);
    mocks.libraryTracks.mockResolvedValue(fresh);
    await loadLibrary("tracks");
    expect(library.tracks.items).toBe(fresh.items);
    expect(library.tracks.total).toBe(1);
    mocks.libraryTracks.mockRejectedValue("offline");
    await loadLibrary("tracks", true);
    expect(library.tracks.items).toBe(fresh.items);
  });
});
