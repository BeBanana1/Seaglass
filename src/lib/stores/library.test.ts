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
