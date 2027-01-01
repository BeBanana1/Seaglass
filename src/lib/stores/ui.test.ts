import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Pin, UiSettings } from "../ipc";

// Interface settings saves (#271): one at a time, in order, and a refused one only undoes
// its own fields.
const mocks = vi.hoisted(() => ({
  uiSettings: vi.fn(),
  setUiSettings: vi.fn(),
  setPins: vi.fn(),
  setHomeLayout: vi.fn(),
  setHomeFeatured: vi.fn(),
  resetHomeLayout: vi.fn(),
  setListSort: vi.fn(),
}));
vi.mock("../ipc", () => ({ commands: mocks }));

const {
  initUi,
  ui,
  updateUiSettings,
  togglePin,
  movePin,
  placePin,
  isPinned,
  saveHomeLayout,
  setHomeFeatured,
  resetHomeLayout,
  saveListSort,
  setAccent,
  setBarSignalPath,
  setContentFilter,
  toggleFavoriteTheme,
  openLyricsPanel,
  setNowPlayingPanel,
  setLibraryTree,
  reloadAccountSettings,
} = await import("./ui.svelte");
const { platform } = await import("../platform.svelte");

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
const sent = (call: number) => mocks.setUiSettings.mock.calls[call][0] as UiSettings;

beforeEach(() => {
  mocks.setUiSettings.mockReset();
  mocks.setUiSettings.mockResolvedValue(undefined);
  mocks.setPins.mockReset();
  mocks.setPins.mockResolvedValue([]);
  ui.settings = { ...ui.settings, zoom: 100, discord: false, pins: [] };
});

describe("settings of another account (#408)", () => {
  const FOLDER = "f0000000-0000-4000-8000-000000000001";
  const opened = { open: true, playlists: true, folders: [FOLDER] };
  const kept = { ...opened, folders: [] };

  it("no longer have the folders the former one left open (#469)", async () => {
    ui.settings = { ...ui.settings, libraryTree: opened };
    mocks.uiSettings.mockResolvedValueOnce({ ...ui.settings, libraryTree: kept });
    await reloadAccountSettings();
    expect(ui.settings.libraryTree).toEqual(kept);
  });

  it("keep a branch closed while they are read, without the former folders (#469)", async () => {
    ui.settings = { ...ui.settings, libraryTree: opened };
    mocks.uiSettings.mockResolvedValueOnce({ ...ui.settings, libraryTree: kept });
    const reading = reloadAccountSettings();
    const saving = setLibraryTree({ ...opened, open: false });
    await Promise.all([reading, saving]);
    const closed = { ...kept, open: false };
    expect(ui.settings.libraryTree).toEqual(closed);
    expect(sent(0).libraryTree).toEqual(closed);
  });

  it("go back to what was read when that change is refused (#469)", async () => {
    ui.settings = { ...ui.settings, libraryTree: opened };
    mocks.uiSettings.mockResolvedValueOnce({ ...ui.settings, libraryTree: kept });
    mocks.setUiSettings.mockRejectedValueOnce("locked");
    const reading = reloadAccountSettings();
    const saving = setLibraryTree({ ...opened, open: false });
    await reading;
    await expect(saving).rejects.toBe("locked");
    expect(ui.settings.libraryTree).toEqual(kept);
  });
});

describe("settings that could not be read at launch (#350)", () => {
  // `apply` writes the theme on the page.
  beforeEach(() => {
    const root = { dataset: {}, style: { setProperty() {}, removeProperty() {} } };
    vi.stubGlobal("document", { documentElement: root });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("are read again before a save, never replaced by the defaults", async () => {
    const saved = { ...ui.settings, zoom: 125, easterEggs: false };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();
    expect(ui.settings.zoom).toBe(100);

    // Still unreadable: nothing is saved, the change is undone.
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await expect(updateUiSettings({ discord: true })).rejects.toBe("locked");
    expect(mocks.setUiSettings).not.toHaveBeenCalled();
    expect(ui.settings.discord).toBe(false);

    mocks.uiSettings.mockResolvedValueOnce(saved);
    await updateUiSettings({ discord: true });
    expect(sent(0)).toEqual({ ...saved, discord: true });
    expect(ui.settings).toEqual({ ...saved, discord: true });

    // Read once: the next save goes straight on.
    await updateUiSettings({ zoom: 90 });
    expect(mocks.uiSettings).toHaveBeenCalledTimes(3);
    expect(sent(1)).toEqual({ ...saved, discord: true, zoom: 90 });
  });

  it("keep the pins already saved when one is added", async () => {
    const [old, added]: Pin[] = [{ kind: "likedTracks" }, { kind: "later" }];
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();

    // Still unreadable: nothing is saved.
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await expect(togglePin(added)).rejects.toBe("locked");
    expect(mocks.setPins).not.toHaveBeenCalled();

    mocks.uiSettings.mockResolvedValueOnce({ ...ui.settings, pins: [old] });
    mocks.setPins.mockImplementationOnce(async (pins: Pin[]) => pins);
    await togglePin(added);
    expect(mocks.setPins).toHaveBeenCalledExactlyOnceWith([old, added]);
    expect(ui.settings.pins).toEqual([old, added]);
  });

  it("do not unpin what did not show as pinned", async () => {
    const pin: Pin = { kind: "likedTracks" };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();
    mocks.uiSettings.mockResolvedValueOnce({ ...ui.settings, pins: [pin] });
    await togglePin(pin);
    expect(mocks.setPins).not.toHaveBeenCalled();
    expect(isPinned(pin)).toBe(true);
  });

  it("keep the other accents, favorite themes and filters", async () => {
    ui.settings = { ...ui.settings, theme: "seaglass", accents: {}, favoriteThemes: [] };
    const saved: UiSettings = {
      ...ui.settings,
      theme: "studio",
      accents: { studio: "#ff5c8a", seaglass: "#4cc9f0" },
      favoriteThemes: ["studio"],
      content: { hideExplicit: true, hideAi: true },
    };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();
    mocks.uiSettings.mockResolvedValueOnce(saved);
    await Promise.all([
      setAccent("#c8ff00"),
      toggleFavoriteTheme("atelier"),
      setContentFilter({ ...ui.settings.content, hideAi: false }),
    ]);
    const all = {
      ...saved,
      accents: { studio: "#ff5c8a", seaglass: "#c8ff00" },
      favoriteThemes: ["studio", "atelier"],
      content: { hideExplicit: true, hideAi: false },
    };
    expect(mocks.setUiSettings).toHaveBeenLastCalledWith(all);
    expect(ui.settings).toEqual(all);
  });
});

describe("signal path of the player bar (#512)", () => {
  it("is saved once, and not again by a click on the same choice", async () => {
    await setBarSignalPath("detailed");
    expect(sent(0).barSignalPath).toBe("detailed");
    await setBarSignalPath("detailed");
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(1);
  });
});

describe("panels of Now playing (#473)", () => {
  beforeEach(() => {
    const root = { dataset: {}, style: { setProperty() {}, removeProperty() {} } };
    vi.stubGlobal("document", { documentElement: root });
    ui.nowPlayingPanel = null;
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    platform.mobile = false;
  });

  it("come back at launch on desktop, not on Android", async () => {
    const saved: UiSettings = { ...ui.settings, nowPlayingPanel: "lyrics" };
    mocks.uiSettings.mockResolvedValue(saved);
    platform.mobile = true;
    await initUi();
    expect(ui.nowPlayingPanel).toBe(null);
    platform.mobile = false;
    await initUi();
    expect(ui.nowPlayingPanel).toBe("lyrics");
  });

  it("are saved when opened or closed on desktop, not on Android", async () => {
    await setNowPlayingPanel("both");
    expect(sent(0).nowPlayingPanel).toBe("both");
    await setNowPlayingPanel(null);
    expect(sent(1).nowPlayingPanel).toBe(null);
    platform.mobile = true;
    await setNowPlayingPanel("queue");
    expect(ui.nowPlayingPanel).toBe("queue");
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(2);
  });

  it("show the lyrics from the line above the player bar, and keep the queue (#474)", () => {
    openLyricsPanel();
    expect(ui.nowPlayingPanel).toBe("lyrics");
    ui.nowPlayingPanel = "queue";
    openLyricsPanel();
    expect(ui.nowPlayingPanel).toBe("both");
    mocks.setUiSettings.mockClear();
    openLyricsPanel();
    expect(ui.nowPlayingPanel).toBe("both");
    expect(mocks.setUiSettings).not.toHaveBeenCalled();
  });

  it("open even if the choice cannot be saved", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    mocks.setUiSettings.mockRejectedValueOnce("locked");
    await setNowPlayingPanel("lyrics");
    expect(ui.nowPlayingPanel).toBe("lyrics");
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });
});

describe("updateUiSettings", () => {
  it("applies at once and saves one change at a time, in order", async () => {
    let release!: () => void;
    mocks.setUiSettings.mockReturnValueOnce(new Promise<void>((resolve) => (release = resolve)));
    const first = updateUiSettings({ zoom: 110 });
    const second = updateUiSettings({ discord: true });
    expect(ui.settings.zoom).toBe(110);
    expect(ui.settings.discord).toBe(true);
    await flush();
    // The second waits for the first, which already carries both changes.
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(1);
    expect(sent(0)).toMatchObject({ zoom: 110, discord: true });
    release();
    await first;
    await second;
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(2);
    expect(sent(1)).toMatchObject({ zoom: 110, discord: true });
  });

  it("a refused save only undoes its own fields, before the next save", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk"));
    const refused = updateUiSettings({ zoom: 125 });
    const kept = updateUiSettings({ discord: true });
    await expect(refused).rejects.toThrow("disk");
    await kept;
    expect(ui.settings).toMatchObject({ zoom: 100, discord: true });
    expect(sent(1)).toMatchObject({ zoom: 100, discord: true });
  });

  it("does not undo a field changed again since", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk"));
    const refused = updateUiSettings({ zoom: 125 });
    const later = updateUiSettings({ zoom: 150 });
    await expect(refused).rejects.toThrow("disk");
    await later;
    expect(ui.settings.zoom).toBe(150);
  });

  it("reverts to the original persisted value on consecutive failures", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk 1"));
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk 2"));
    const first = updateUiSettings({ zoom: 110 });
    const second = updateUiSettings({ zoom: 125 });
    await expect(first).rejects.toThrow("disk 1");
    await expect(second).rejects.toThrow("disk 2");
    expect(ui.settings.zoom).toBe(100);
  });

  it("does not clobber a newer value on ABA toggle failure", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("transient"));
    const first = updateUiSettings({ discord: true });
    const second = updateUiSettings({ discord: false });
    const third = updateUiSettings({ discord: true });
    await expect(first).rejects.toThrow("transient");
    await second;
    await third;
    expect(ui.settings.discord).toBe(true);
  });

  it("serializes partial writers with updateUiSettings", async () => {
    let release!: () => void;
    mocks.setUiSettings.mockReturnValueOnce(new Promise<void>((resolve) => (release = resolve)));
    const first = updateUiSettings({ zoom: 110 });
    const pin = togglePin({ kind: "playlist", uuid: "p1", title: "Mix" });
    await flush();
    expect(mocks.setPins).not.toHaveBeenCalled();
    release();
    await first;
    await pin;
    expect(mocks.setPins).toHaveBeenCalledTimes(1);
  });

  // The answer lands on the settings as they are then, not on the object replaced meanwhile (#291).
  const home = { sections: [], featured: true } as unknown as UiSettings["home"];
  const sorts = [{ list: "likedTracks", key: "title", descending: true }] as UiSettings["sorts"];
  const pin: Pin = { kind: "playlist", uuid: "p1", title: "Mix" };
  it.each([
    ["pins", mocks.setPins, [pin], () => togglePin(pin)],
    ["home", mocks.setHomeLayout, home, () => saveHomeLayout([])],
    ["home", mocks.setHomeFeatured, home, () => setHomeFeatured(true)],
    ["home", mocks.resetHomeLayout, home, () => resetHomeLayout()],
    [
      "sorts",
      mocks.setListSort,
      sorts,
      () => saveListSort("likedTracks", { key: "title", descending: true }),
    ],
  ] as const)(
    "keeps %s saved while another setting changes",
    async (key, command, answer, save) => {
      let release!: (value: unknown) => void;
      command.mockReturnValueOnce(new Promise((resolve) => (release = resolve)));
      const saving = save();
      await flush();
      const other = updateUiSettings({ zoom: 110 });
      release(answer);
      await saving;
      await other;
      expect(ui.settings[key]).toEqual(answer);
      expect(sent(0)).toMatchObject({ [key]: answer, zoom: 110 });
    },
  );

  it("adds up two quick pins, and moves one of a list just changed", async () => {
    mocks.setPins.mockImplementation((pins: Pin[]) => Promise.resolve(pins));
    const other: Pin = { kind: "mix", id: "m1", title: "Daily" } as unknown as Pin;
    const both = [togglePin(pin), togglePin(other), movePin(other, -1)];
    await Promise.all(both);
    expect(ui.settings.pins).toEqual([other, pin]);
    // The limit counts the pins still on their way.
    const third: Pin = { kind: "playlist", uuid: "p3", title: "C" };
    const fourth: Pin = { kind: "playlist", uuid: "p4", title: "D" };
    expect(await Promise.all([togglePin(third, 3), togglePin(fourth, 3)])).toEqual([
      "changed",
      "full",
    ]);
    expect(isPinned(fourth)).toBe(false);
    // Two quick clicks to unpin: the second one has nothing left to save.
    mocks.setPins.mockClear();
    expect(await Promise.all([togglePin(pin), togglePin(pin)])).toEqual(["changed", "unchanged"]);
    expect(ui.settings.pins).toEqual([other, third]);
    expect(mocks.setPins).toHaveBeenCalledTimes(1);
  });

  it("puts a pin next to another one, whatever changes before its turn (#505)", async () => {
    mocks.setPins.mockImplementation((pins: Pin[]) => Promise.resolve(pins));
    const [a, b, c, d]: Pin[] = ["a", "b", "c", "d"].map((id) => ({ kind: "mix", id, title: id }));
    ui.settings = { ...ui.settings, pins: [a, b, c] };
    // `a` leaves, which shifts the others: `d` still goes before `c`.
    await Promise.all([togglePin(a), placePin(d, c)]);
    expect(ui.settings.pins).toEqual([b, d, c]);
    // The neighbor is gone: at the end.
    await Promise.all([togglePin(d), placePin(a, d)]);
    expect(ui.settings.pins).toEqual([b, c, a]);
    // Pinned already: moved, never twice, with the title it has.
    await placePin({ ...a, title: "other" } as Pin, b);
    expect(ui.settings.pins).toEqual([a, b, c]);
    await placePin(a, null);
    expect(ui.settings.pins).toEqual([b, c, a]);
    // Where it is already: nothing to save.
    mocks.setPins.mockClear();
    await Promise.all([placePin(c, a), placePin(c, c), placePin(a, null)]);
    expect(mocks.setPins).not.toHaveBeenCalled();
  });

  it("compares objects by value", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk"));
    const content = { ...ui.settings.content };
    await expect(
      updateUiSettings({
        content: { hideExplicit: !content.hideExplicit, hideAi: content.hideAi },
      }),
    ).rejects.toThrow("disk");
    expect(ui.settings.content).toEqual(content);
  });
});
