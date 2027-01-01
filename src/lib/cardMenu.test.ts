import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MediaItem, Pin } from "./ipc";

// "Pin" in the menu of a card (#505).
const mocks = vi.hoisted(() => ({
  uiSettings: vi.fn(),
  setPins: vi.fn(),
}));
vi.mock("./ipc", () => ({ commands: mocks, events: {} }));

const { cardMenu } = await import("./cardMenu");
const { platform } = await import("./platform.svelte");
const { toasts } = await import("./stores/toasts.svelte");
const { MAX_DRIVE_TILES, ui } = await import("./stores/ui.svelte");
const { t } = await import("./i18n.svelte");

const UUID = "1b7a5f3e-2c4d-4e6f-8a9b-0c1d2e3f4a5b";
// Only what the menu reads.
const card = (item: object) => item as MediaItem;
const album = card({ kind: "album", id: 42, title: "Discovery", artists: [] });
const playlist = card({ kind: "playlist", uuid: UUID, title: "Route", mine: true });
const mix = card({ kind: "mix", id: "0abc", title: "Mix 1" });
const artist = card({ kind: "artist", id: 7, name: "Daft Punk" });

const pinEntry = (item: MediaItem) =>
  cardMenu(item).flatMap((e) => (e !== "separator" && e.icon === "pin" ? [e] : []))[0];

beforeEach(() => {
  vi.clearAllMocks();
  mocks.setPins.mockImplementation(async (pins: Pin[]) => pins);
  platform.mobile = false;
  toasts.items = [];
  ui.settings = { ...ui.settings, pins: [] };
  mocks.uiSettings.mockImplementation(async () => ui.settings);
});

describe("pinning from a card's menu", () => {
  it.each<[MediaItem, Pin]>([
    [album, { kind: "album", id: 42, title: "Discovery" }],
    [playlist, { kind: "playlist", uuid: UUID, title: "Route" }],
    [mix, { kind: "mix", id: "0abc", title: "Mix 1" }],
  ])("pins, then unpins: %o", async (item, pin) => {
    expect(pinEntry(item)).toMatchObject({ label: t.menu.pin, filled: false });
    await pinEntry(item).action();
    expect(ui.settings.pins).toEqual([pin]);

    expect(pinEntry(item)).toMatchObject({ label: t.menu.unpin, filled: true });
    await pinEntry(item).action();
    expect(ui.settings.pins).toEqual([]);
    // The sidebar shows it.
    expect(toasts.items).toEqual([]);
  });

  it("is not offered for an artist", () => {
    expect(pinEntry(artist)).toBeUndefined();
  });

  it("says why a pin is refused", async () => {
    mocks.setPins.mockRejectedValueOnce("too many pins");
    await pinEntry(album).action();
    expect(ui.settings.pins).toEqual([]);
    expect(toasts.items).toMatchObject([{ level: "error", message: "too many pins" }]);
  });
});

describe("on Android, the tiles of the driving mode", () => {
  beforeEach(() => {
    platform.mobile = true;
  });

  it("are not on screen: a message says what changed", async () => {
    expect(pinEntry(album).label).toBe(t.drive.pin);
    await pinEntry(album).action();
    expect(pinEntry(album).label).toBe(t.drive.unpin);
    await pinEntry(album).action();
    expect(toasts.items.map((toast) => toast.message)).toEqual([
      t.drive.pinned("Discovery"),
      t.drive.unpinned("Discovery"),
    ]);
  });

  it("say it once for two quick taps", async () => {
    const twice = () => {
      const entry = pinEntry(album);
      return Promise.all([entry.action(), entry.action()]);
    };
    await twice();
    expect(toasts.items.map((toast) => toast.message)).toEqual([t.drive.pinned("Discovery")]);
    toasts.items = [];
    await twice();
    expect(toasts.items.map((toast) => toast.message)).toEqual([t.drive.unpinned("Discovery")]);
    expect(ui.settings.pins).toEqual([]);
  });

  it("stop at the last one", async () => {
    const full = Array.from({ length: MAX_DRIVE_TILES }, (_, i): Pin => {
      return { kind: "album", id: i + 1, title: `${i}` };
    });
    ui.settings = { ...ui.settings, pins: full };
    await pinEntry(album).action();
    expect(mocks.setPins).not.toHaveBeenCalled();
    expect(toasts.items).toMatchObject([
      { level: "error", message: t.drive.full(MAX_DRIVE_TILES) },
    ]);
  });
});
