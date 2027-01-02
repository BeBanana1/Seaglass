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
/** Choices of a theme that has changed nothing (#513, #527, #530, #571). */
const DEFAULTS = {
  barSignalPath: "theme",
  showNextTrack: false,
  sidebarCover: false,
  controls: "theme",
  icons: "theme",
  nowPlayingBackground: "theme",
  coverShape: "theme",
} as const;
/** The device's dark mode (#513), as `matchMedia` gives it. */
const device = vi.hoisted(() => {
  const dark = { matches: false, change: () => {} };
  const query = (q: string) =>
    q.includes("color-scheme")
      ? {
          get matches() {
            return dark.matches;
          },
          addEventListener: (_: string, run: () => void) => (dark.change = run),
        }
      : { matches: false, addEventListener: () => {} };
  Object.assign(globalThis, { matchMedia: query });
  return dark;
});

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
  followCover,
  applyOptionsToAll,
  resetThemeOptions,
  themeOptionsUntouched,
  iconFamily,
  barButtonShown,
  setBarButtonShown,
  setLyricsSize,
  setTrackRows,
  nowPlayingBackground,
  setTheme,
  setThemeMode,
  setThemeOptions,
  shownScheme,
  themeOptions,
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

  it("keep the saved theme when only the mode is chosen (#513)", async () => {
    ui.settings = { ...ui.settings, theme: "seaglass", themeMode: null };
    const saved: UiSettings = { ...ui.settings, theme: "studio" };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();
    mocks.uiSettings.mockResolvedValueOnce(saved);
    await setThemeMode("light");
    expect(sent(0)).toMatchObject({ theme: "studio-light", themeMode: "light" });
    expect(ui.settings.theme).toBe("studio-light");
  });

  it("go back to the saved theme when the mode is then refused (#513)", async () => {
    ui.settings = { ...ui.settings, theme: "seaglass", themeMode: null };
    const saved: UiSettings = { ...ui.settings, theme: "studio" };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();
    mocks.uiSettings.mockResolvedValueOnce(saved);
    mocks.setUiSettings.mockRejectedValueOnce("full");
    await expect(setThemeMode("light")).rejects.toBe("full");
    expect(ui.settings).toMatchObject({ theme: "studio", themeMode: null });
  });

  it("are what goes to every theme, and what comes back (#513)", async () => {
    const common = DEFAULTS;
    ui.settings = {
      ...ui.settings,
      ...common,
      theme: "seaglass",
      themeMode: null,
      themeOptions: {},
    };
    const saved: UiSettings = {
      ...ui.settings,
      theme: "studio",
      sidebarCover: true,
      themeOptions: { studio: { ...common, showNextTrack: true }, riso: { ...common } },
    };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();

    // Still unreadable: nothing is saved.
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await expect(applyOptionsToAll()).rejects.toBe("locked");
    expect(mocks.setUiSettings).not.toHaveBeenCalled();

    mocks.uiSettings.mockResolvedValueOnce(saved);
    const undo = await applyOptionsToAll();
    expect(sent(0)).toEqual({ ...saved, ...common, showNextTrack: true, themeOptions: {} });
    await undo();
    expect(sent(1)).toEqual(saved);
  });

  it("are what a reset changes, and what comes back (#569)", async () => {
    ui.settings = {
      ...ui.settings,
      ...DEFAULTS,
      theme: "seaglass",
      themeMode: null,
      themeOptions: {},
    };
    const studio = { ...DEFAULTS, showNextTrack: true };
    const riso = { ...DEFAULTS, sidebarCover: true };
    const saved: UiSettings = { ...ui.settings, theme: "studio", themeOptions: { studio, riso } };
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await initUi();

    // Still unreadable: nothing is saved.
    mocks.uiSettings.mockRejectedValueOnce("locked");
    await expect(resetThemeOptions()).rejects.toBe("locked");
    expect(mocks.setUiSettings).not.toHaveBeenCalled();

    mocks.uiSettings.mockResolvedValueOnce(saved);
    const undo = await resetThemeOptions();
    expect(sent(0)).toEqual({ ...saved, themeOptions: { studio: DEFAULTS, riso } });
    await undo();
    expect(sent(1)).toEqual(saved);
  });
});

describe("choices a theme keeps for itself (#513)", () => {
  const common = DEFAULTS;
  const root = { dataset: {} as DOMStringMap, style: { setProperty() {}, removeProperty() {} } };
  beforeEach(() => {
    root.dataset = {};
    vi.stubGlobal("document", { documentElement: root });
    ui.settings = { ...ui.settings, ...common, theme: "studio", themeMode: null, themeOptions: {} };
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    platform.mobile = false;
    ui.settings = { ...ui.settings, ...common, themeOptions: {} };
  });

  it("follow the common ones until they are changed", () => {
    ui.settings = { ...ui.settings, showNextTrack: true };
    expect(themeOptions()).toEqual({ ...common, showNextTrack: true });
  });

  it("are saved for the theme in use and its other variant, and not again when unchanged", async () => {
    ui.settings = { ...ui.settings, sidebarCover: true };
    await setThemeOptions({ barSignalPath: "compact" });
    await setThemeOptions({ barSignalPath: "compact" });
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(1);
    const own = { ...common, barSignalPath: "compact", sidebarCover: true };
    expect(sent(0).themeOptions).toEqual({ studio: own });
    expect(sent(0).barSignalPath).toBe("theme");

    ui.settings = { ...ui.settings, theme: "studio-light" };
    expect(themeOptions()).toEqual(own);
    ui.settings = { ...ui.settings, theme: "atelier" };
    expect(themeOptions()).toEqual({ ...common, sidebarCover: true });
  });

  it("go to every theme at once, and come back", async () => {
    const before = {
      atelier: { ...common, sidebarCover: true },
      studio: { ...common, showNextTrack: true },
    };
    ui.settings = { ...ui.settings, themeOptions: before, accents: { riso: "#3ddc97" } };
    const undo = await applyOptionsToAll();
    expect(sent(0)).toMatchObject({ ...common, showNextTrack: true, themeOptions: {} });
    expect(sent(0).accents).toEqual({ riso: "#3ddc97" });
    ui.settings = { ...ui.settings, theme: "atelier" };
    expect(themeOptions()).toEqual({ ...common, showNextTrack: true });
    await undo();
    expect(sent(1)).toMatchObject({ ...common, themeOptions: before });
  });

  it("go back to the defaults for the theme in use only, whatever the common ones (#569)", async () => {
    const riso = { ...common, sidebarCover: true };
    const accents = { studio: "#3ddc97" };
    ui.settings = {
      ...ui.settings,
      barSignalPath: "compact",
      showNextTrack: true,
      themeOptions: { riso },
      accents,
    };
    expect(themeOptionsUntouched()).toBe(false);
    const undo = await resetThemeOptions();
    expect(themeOptions()).toEqual(common);
    expect(themeOptionsUntouched()).toBe(true);
    expect(sent(0)).toMatchObject({ barSignalPath: "compact", showNextTrack: true, accents });
    expect(sent(0).themeOptions).toEqual({ riso, studio: common });

    // Undone from another theme, changed meanwhile: that one keeps its choices.
    await setTheme("atelier");
    await setThemeOptions({ icons: "bold" });
    const atelier = themeOptions();
    await undo();
    expect(ui.settings.themeOptions).toEqual({ riso, atelier });
  });

  it("get back those the theme had when its reset is undone (#569)", async () => {
    const studio = { ...common, controls: "thin", showNextTrack: true } as const;
    ui.settings = { ...ui.settings, themeOptions: { studio } };
    const undo = await resetThemeOptions();
    expect(ui.settings.themeOptions).toEqual({ studio: common });
    await undo();
    expect(ui.settings.themeOptions).toEqual({ studio });
  });

  it("keep on a phone those that only count on desktop, when reset (#569)", async () => {
    const desktop = { barSignalPath: "compact", showNextTrack: true, sidebarCover: true } as const;
    const studio = { ...common, ...desktop };
    ui.settings = { ...ui.settings, themeOptions: { studio } };
    expect(themeOptionsUntouched()).toBe(false);
    platform.mobile = true;
    expect(themeOptionsUntouched()).toBe(true);

    await setThemeOptions({ controls: "thin", icons: "bold" });
    expect(themeOptionsUntouched()).toBe(false);
    await resetThemeOptions();
    expect(themeOptions()).toEqual(studio);
    expect(themeOptionsUntouched()).toBe(true);
  });

  it("have nothing to reset when only a background out of sight is left (#569)", () => {
    ui.settings = { ...ui.settings, nowPlayingBackground: "cover" };
    expect(themeOptionsUntouched()).toBe(true);
    ui.settings = { ...ui.settings, theme: "riso" };
    expect(themeOptionsUntouched()).toBe(false);
  });

  it("mark the page with the style of the controls, when it is not the theme's (#527)", async () => {
    await setTheme("atelier");
    expect(root.dataset).not.toHaveProperty("controls");
    await setThemeOptions({ controls: "thin" });
    expect(root.dataset.controls).toBe("thin");
    await setTheme("atelier-dark");
    expect(root.dataset.controls).toBe("thin");
    await setTheme("noir");
    expect(root.dataset).not.toHaveProperty("controls");

    await setThemeOptions({ controls: "thick" });
    const undo = await applyOptionsToAll();
    await setTheme("riso");
    expect(root.dataset.controls).toBe("thick");
    // One theme back to its own look, while the others keep the common one.
    await setThemeOptions({ controls: "theme" });
    expect(root.dataset).not.toHaveProperty("controls");
    await undo();
    await setTheme("atelier");
    expect(root.dataset.controls).toBe("thin");
  });

  it("take the theme's icons until others are chosen (#527)", async () => {
    expect(iconFamily()).toBe("light");
    await setThemeOptions({ icons: "bold" });
    expect(iconFamily()).toBe("bold");
    await setTheme("aero");
    expect(iconFamily()).toBe("regular");
  });

  it("show a background of Now playing the theme offers (#530)", async () => {
    ui.settings = { ...ui.settings, nowPlayingBackground: "cover" };
    expect(nowPlayingBackground()).toBe("theme");
    await setTheme("riso");
    expect(nowPlayingBackground()).toBe("cover");
    await setThemeOptions({ nowPlayingBackground: "plain" });
    await setTheme("riso-dark");
    expect(nowPlayingBackground()).toBe("plain");
  });

  it("give every theme the background that shows, not one kept out of sight (#530)", async () => {
    ui.settings = { ...ui.settings, nowPlayingBackground: "cover" };
    const undo = await applyOptionsToAll();
    expect(sent(0).nowPlayingBackground).toBe("theme");
    await undo();
    expect(sent(1).nowPlayingBackground).toBe("cover");
  });

  it("keep the cover shape per theme family, share it with all, and reset it on mobile (#571)", async () => {
    await setTheme("atelier");
    expect(themeOptions().coverShape).toBe("theme");
    await setThemeOptions({ coverShape: "vinyl" });
    expect(themeOptions().coverShape).toBe("vinyl");
    await setTheme("atelier-dark");
    expect(themeOptions().coverShape).toBe("vinyl");
    await setTheme("noir");
    expect(themeOptions().coverShape).toBe("theme");

    await setTheme("atelier");
    const undoAll = await applyOptionsToAll();
    await setTheme("riso");
    expect(themeOptions().coverShape).toBe("vinyl");
    await undoAll();
    expect(themeOptions().coverShape).toBe("theme");

    platform.mobile = true;
    await setTheme("atelier");
    expect(themeOptionsUntouched()).toBe(false);
    await resetThemeOptions();
    expect(themeOptions().coverShape).toBe("theme");
    expect(themeOptionsUntouched()).toBe(true);
  });
});

describe("comfort options (#529)", () => {
  const root = { dataset: {} as DOMStringMap, style: { setProperty() {}, removeProperty() {} } };
  const defaults = { trackRows: "normal", lyricsSize: "normal", hiddenBarButtons: [] } as const;
  beforeEach(() => {
    root.dataset = {};
    vi.stubGlobal("document", { documentElement: root });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    platform.mobile = false;
    ui.settings = { ...ui.settings, ...defaults, hiddenBarButtons: [] };
  });

  it("go to the page as soon as they are chosen, and leave it with the default", async () => {
    await setTrackRows("compact");
    await setLyricsSize("large");
    expect(root.dataset).toMatchObject({ trackRows: "compact", lyricsSize: "large" });
    expect(sent(1)).toMatchObject({ trackRows: "compact", lyricsSize: "large" });
    await setTrackRows("normal");
    await setLyricsSize("normal");
    expect(root.dataset).toEqual({});
  });

  it("come back when the save is refused", async () => {
    mocks.setUiSettings.mockRejectedValueOnce("locked");
    await expect(setLyricsSize("small")).rejects.toBe("locked");
    expect(root.dataset).toEqual({});
  });

  it("never lower the rows on a phone", async () => {
    platform.mobile = true;
    ui.settings = { ...ui.settings, trackRows: "compact" };
    await setLyricsSize("large");
    expect(root.dataset).toEqual({ lyricsSize: "large" });
  });

  it("hide and show the buttons of the bar one by one", async () => {
    // Two quick clicks: the second one keeps what the first one did.
    await Promise.all([
      setBarButtonShown("sleepTimer", false),
      setBarButtonShown("miniPlayer", false),
    ]);
    expect(sent(1).hiddenBarButtons).toEqual(["sleepTimer", "miniPlayer"]);
    expect(barButtonShown("suggestions")).toBe(true);
    expect(barButtonShown("sleepTimer")).toBe(false);
    await setBarButtonShown("sleepTimer", true);
    expect(ui.settings.hiddenBarButtons).toEqual(["miniPlayer"]);
  });
});

describe("light, dark or the device's mode (#513)", () => {
  const root = { dataset: {} as DOMStringMap, style: { setProperty() {}, removeProperty() {} } };
  beforeEach(() => {
    vi.stubGlobal("document", { documentElement: root });
    ui.settings = { ...ui.settings, theme: "studio", themeMode: null };
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    device.matches = false;
    ui.systemDark = false;
    ui.settings = { ...ui.settings, theme: "seaglass", themeMode: null };
  });

  it("takes the variant of the mode, and saves both", async () => {
    await setThemeMode("light");
    expect(sent(0)).toMatchObject({ theme: "studio-light", themeMode: "light" });
    expect(root.dataset).toMatchObject({ theme: "studio", scheme: "light" });
  });

  it("stays when a theme without that variant is picked", async () => {
    await setThemeMode("light");
    await setTheme("cyberpunk");
    expect(sent(1)).toMatchObject({ theme: "cyberpunk", themeMode: "light" });
    expect(shownScheme()).toBe("light");
  });

  it("is remembered with the first theme picked: the gallery does not turn over", async () => {
    ui.settings = { ...ui.settings, theme: "atelier" };
    await setTheme("cyberpunk");
    expect(sent(0)).toMatchObject({ theme: "cyberpunk", themeMode: "light" });
  });

  it("gives the variant of the device at launch, then follows it without a save", async () => {
    device.matches = ui.systemDark = true;
    mocks.uiSettings.mockResolvedValueOnce({
      ...ui.settings,
      theme: "studio-light",
      themeMode: "system",
    });
    await initUi();
    expect(ui.settings.theme).toBe("studio");
    expect(root.dataset.scheme).toBe("dark");

    device.matches = false;
    device.change();
    expect(ui.settings.theme).toBe("studio-light");
    expect(root.dataset.scheme).toBe("light");
    expect(shownScheme()).toBe("light");
    expect(mocks.setUiSettings).not.toHaveBeenCalled();
  });

  it.each<[string, Partial<UiSettings>]>([
    ["the mode", { themeMode: "light" }],
    ["the theme and the mode", { theme: "cyberpunk", themeMode: "dark" }],
  ])(
    "keeps the device's variant when %s is refused after a failed launch (#540)",
    async (_, change) => {
      device.matches = ui.systemDark = true;
      const saved: UiSettings = { ...ui.settings, theme: "studio-light", themeMode: "system" };
      mocks.uiSettings.mockRejectedValueOnce("locked");
      await initUi();
      mocks.uiSettings.mockResolvedValueOnce(saved);
      mocks.setUiSettings.mockRejectedValueOnce("full");
      await expect(updateUiSettings(change)).rejects.toBe("full");
      expect(ui.settings).toMatchObject({ theme: "studio", themeMode: "system" });
    },
  );

  it("does not follow the device once light or dark is chosen", async () => {
    mocks.uiSettings.mockResolvedValueOnce({ ...ui.settings, themeMode: "dark" });
    await initUi();
    device.matches = true;
    device.change();
    device.matches = false;
    device.change();
    expect(ui.settings.theme).toBe("studio");
  });
});

describe("accent that follows the cover (#528)", () => {
  const shown = new Map<string, string>();
  const style = {
    setProperty: (name: string, value: string) => void shown.set(name, value),
    removeProperty: (name: string) => void shown.delete(name),
  };
  beforeEach(() => {
    vi.stubGlobal("document", { documentElement: { dataset: {}, style } });
    ui.settings = { ...ui.settings, theme: "studio", accents: {} };
  });
  afterEach(() => {
    followCover(null);
    shown.clear();
    vi.unstubAllGlobals();
    ui.settings = { ...ui.settings, theme: "seaglass", accents: {} };
  });

  it("changes with the track, and is the theme's own without a color", async () => {
    followCover("#ff5c8a");
    expect(shown.has("--accent")).toBe(false);
    await setAccent("cover");
    expect(sent(0).accents).toEqual({ studio: "cover" });
    expect(shown.get("--accent")).toBe("#ff5c8a");
    followCover("#3ddc97");
    expect(shown.get("--accent")).toBe("#3ddc97");
    expect(shown.get("--album")).toBe("#3ddc97");
    followCover("#808080");
    expect(shown.has("--accent")).toBe(false);
    expect(shown.get("--album")).toBe("#808080");
    followCover("#3ddc97");
    followCover(undefined);
    expect([...shown.keys()]).toEqual([]);
  });

  it("leaves a color chosen by hand and the other themes alone", async () => {
    await setAccent("cover");
    followCover("#3ddc97");
    await setTheme("atelier");
    expect(shown.has("--accent")).toBe(false);
    await setAccent("#1f3a6b");
    followCover("#ff5c8a");
    expect(shown.get("--accent")).toBe("#1f3a6b");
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
