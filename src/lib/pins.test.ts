import { beforeEach, describe, expect, it, vi } from "vitest";
import type { TrackSort } from "./ipc";
import { entry } from "./testing/tracks";

// Driving mode (gitea#193): a tile reads its source in its page's order, remembered sort included.
const mocks = vi.hoisted(() => ({
  playlist: vi.fn(),
  album: vi.fn(),
  libraryTracks: vi.fn(),
  mix: vi.fn(),
  saveForLater: vi.fn(),
  smartList: vi.fn(),
  customSmartListTracks: vi.fn(),
  playTracks: vi.fn(),
  sorts: new Map<string, TrackSort>(),
}));

vi.mock("./ipc", () => ({
  commands: {
    playlist: mocks.playlist,
    album: mocks.album,
    libraryTracks: mocks.libraryTracks,
    mix: mocks.mix,
    saveForLater: mocks.saveForLater,
    smartList: mocks.smartList,
    customSmartListTracks: mocks.customSmartListTracks,
    playTracks: mocks.playTracks,
  },
}));
vi.mock("./stores/ui.svelte", () => ({
  listSort: (list: string, fallback: TrackSort) => mocks.sorts.get(list) ?? fallback,
}));

const { playPin } = await import("./pins");
const { t } = await import("./i18n.svelte");

const UUID = "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5b";
const old = entry({ title: "B", addedAt: 1 });
const recent = entry({ title: "A", addedAt: 2 });

beforeEach(() => {
  vi.clearAllMocks();
  mocks.sorts.clear();
  mocks.playlist.mockResolvedValue({ tracks: [old, recent] });
  mocks.libraryTracks.mockResolvedValue({ items: [recent, old] });
});

describe("playPin", () => {
  it("plays a playlist in its order with no remembered sort", async () => {
    await playPin({ kind: "playlist", uuid: UUID, title: "Route" }, false);
    expect(mocks.playTracks).toHaveBeenCalledWith([old.id, recent.id], 0, false, {
      kind: "playlist",
      uuid: UUID,
      title: "Route",
    });
  });

  it("follows the playlist's remembered sort", async () => {
    mocks.sorts.set(UUID, { key: "added", descending: true });
    await playPin({ kind: "playlist", uuid: UUID, title: "Route" }, true);
    expect(mocks.playTracks).toHaveBeenCalledWith([recent.id, old.id], 0, true, expect.anything());
  });

  it("plays an album in its order (#505)", async () => {
    mocks.album.mockResolvedValue({ tracks: [recent, old] });
    await playPin({ kind: "album", id: 42, title: "Discovery" }, false);
    expect(mocks.album).toHaveBeenCalledWith(42);
    expect(mocks.playTracks).toHaveBeenCalledWith([recent.id, old.id], 0, false, {
      kind: "album",
      id: 42,
      title: "Discovery",
    });
  });

  it("follows the remembered sort of the liked tracks", async () => {
    mocks.sorts.set("likedTracks", { key: "title", descending: false });
    await playPin({ kind: "likedTracks" }, false);
    expect(mocks.playTracks).toHaveBeenCalledWith([recent.id, old.id], 0, false, {
      kind: "likedTracks",
    });
  });

  it('keeps only the tracks of "Save for later"', async () => {
    mocks.saveForLater.mockResolvedValue({
      items: [
        { kind: "album", id: 9 },
        { kind: "track", ...old },
      ],
    });
    await playPin({ kind: "later" }, false);
    expect(mocks.playTracks).toHaveBeenCalledWith([old.id], 0, false, { kind: "later" });
  });

  it("plays a smart playlist in the backend's order (gitea#383)", async () => {
    mocks.smartList.mockResolvedValue([recent, old]);
    await playPin({ kind: "smart", list: "onRepeat" }, false);
    expect(mocks.smartList).toHaveBeenCalledWith("onRepeat");
    expect(mocks.playTracks).toHaveBeenCalledWith([recent.id, old.id], 0, false, {
      kind: "smart",
      list: "onRepeat",
    });
  });

  it("plays a custom smart playlist in the backend's order (#153)", async () => {
    mocks.customSmartListTracks.mockResolvedValue([old, recent]);
    await playPin({ kind: "customSmart", id: "smart-custom-0000000000000001", title: "Mix" }, true);
    expect(mocks.customSmartListTracks).toHaveBeenCalledWith("smart-custom-0000000000000001");
    expect(mocks.playTracks).toHaveBeenCalledWith([old.id, recent.id], 0, true, {
      kind: "customSmart",
      id: "smart-custom-0000000000000001",
      title: "Mix",
    });
  });

  // The backend drops a source without a title, and "Played from" with it.
  it("names a pin without a title after its kind", async () => {
    mocks.album.mockResolvedValue({ tracks: [old] });
    await playPin({ kind: "album", id: 42, title: "" }, false);
    await playPin({ kind: "playlist", uuid: UUID, title: "" }, false);
    expect(mocks.playTracks.mock.calls.map((call) => call[3])).toEqual([
      { kind: "album", id: 42, title: t.format.album },
      { kind: "playlist", uuid: UUID, title: t.format.playlist },
    ]);
  });

  it("refuses an empty source without playing anything", async () => {
    mocks.playlist.mockResolvedValue({ tracks: [] });
    await expect(playPin({ kind: "playlist", uuid: UUID, title: "Vide" }, false)).rejects.toThrow();
    expect(mocks.playTracks).not.toHaveBeenCalled();
  });
});
