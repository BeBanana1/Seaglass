import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LibraryList, TrackEntry } from "../ipc";
import { entry } from "../testing/tracks";

const mocks = vi.hoisted(() => ({
  cachedLibrary: vi.fn(),
  libraryTracks: vi.fn(),
}));

vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { clearLibrary, library, loadLibrary, refreshLibrary } = await import("./library.svelte");
const { toasts } = await import("./toasts.svelte");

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

  it("says that the copy is not up to date, unless nobody asked for the read (#469)", async () => {
    toasts.items = [];
    mocks.cachedLibrary.mockResolvedValue(list(a, b));
    mocks.libraryTracks.mockRejectedValue("offline");
    await loadLibrary("tracks", false, true);
    expect(library.tracks.items).toHaveLength(2);
    expect(toasts.items).toHaveLength(0);
    await loadLibrary("tracks");
    expect(toasts.items).toHaveLength(1);
    // Nothing to show: the error takes its place either way.
    clearLibrary();
    mocks.cachedLibrary.mockResolvedValue(null);
    await loadLibrary("tracks", false, true);
    expect(library.tracks.error).toBe("offline");
    expect(toasts.items).toHaveLength(1);
  });

  it("reads the list once more when a refresh was asked during a read (#425)", async () => {
    mocks.cachedLibrary.mockResolvedValue(null);
    let answer: (read: LibraryList<TrackEntry>) => void = () => {};
    mocks.libraryTracks.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const fresh = list(a, b);
    mocks.libraryTracks.mockResolvedValue(fresh);
    const first = loadLibrary("tracks");
    await vi.waitFor(() => expect(mocks.libraryTracks).toHaveBeenCalledOnce());
    // Two changes and a visit of the tab: one read is enough for all of them.
    refreshLibrary("tracks");
    refreshLibrary("tracks");
    void loadLibrary("tracks");
    answer(list(b));
    await first;
    await vi.waitFor(() => expect(library.tracks.items).toBe(fresh.items));
    await vi.waitFor(() => expect(library.tracks.loading).toBe(false));
    expect(mocks.libraryTracks).toHaveBeenCalledTimes(2);
  });

  it("does not read again for an account that signed out (#425)", async () => {
    mocks.cachedLibrary.mockResolvedValue(null);
    let fail: (error: unknown) => void = () => {};
    mocks.libraryTracks.mockReturnValueOnce(new Promise((_, reject) => (fail = reject)));
    const first = loadLibrary("tracks");
    await vi.waitFor(() => expect(mocks.libraryTracks).toHaveBeenCalledOnce());
    refreshLibrary("tracks");
    clearLibrary();
    fail("not signed in");
    await first;
    expect(mocks.libraryTracks).toHaveBeenCalledOnce();
    // A tab never opened is read when it is opened.
    refreshLibrary("tracks");
    expect(mocks.libraryTracks).toHaveBeenCalledOnce();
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
