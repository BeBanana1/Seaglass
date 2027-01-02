// Interface settings (theme, accent color, home layout, pins), saved on the backend side.

import {
  commands,
  type BarButton,
  type CloseAction,
  type ContentFilter,
  type GlobalShortcuts,
  type HomeSection,
  type LibraryTree,
  type LyricsSize,
  type Motion,
  type NowPlayingBackground,
  type NowPlayingPanel,
  type Pin,
  type Theme,
  type ThemeMode,
  type ThemeOptions,
  type TrackRows,
  type TrackSort,
  type UiSettings,
} from "../ipc";
import { ACCENT_TOKENS, accentTokens, COVER_ACCENT, coverAccent } from "../accent";
import { setAlbumColor } from "../albumColor";
import type { IconFamily } from "../icons";
import { motionReduced } from "../motion";
import { backgroundShown } from "../nowPlayingBackground";
import { platform } from "../platform.svelte";
import { modeOf, modeWith, schemeIn, themeInMode } from "../themeMode";
import {
  accentBackgrounds,
  familyOf,
  iconFamilyOf,
  themeInfo,
  toggleFavorite,
  type Scheme,
} from "../themes";

/** Media query of the device, followed live (none outside a browser, #271). */
const media = (query: string) => (typeof matchMedia === "function" ? matchMedia(query) : null);

/** The system's "reduce motion" setting. */
const reducedMotion = media("(prefers-reduced-motion: reduce)");
/** The system's dark mode (#513). */
const systemDark = media("(prefers-color-scheme: dark)");

export const ui = $state<{
  settings: UiSettings;
  /** Panel open in the "Now playing" view, `null` for none: the saved one on desktop (#473), for
   *  as long as the view is open on Android. */
  nowPlayingPanel: NowPlayingPanel | null;
  /** The device is in dark mode (#513). */
  systemDark: boolean;
}>({
  settings: {
    theme: "seaglass",
    themeMode: null,
    themeOptions: {},
    home: { order: [], hidden: [], featuredHidden: false },
    pins: [],
    accents: {},
    favoriteThemes: [],
    language: "system",
    closeAction: "quit",
    discord: false,
    sorts: [],
    zoom: 100,
    motion: "system",
    easterEggs: true,
    content: { hideExplicit: false, hideAi: true },
    globalShortcuts: { enabled: false, bindings: {} },
    autoUpdates: true,
    jam: true,
    releaseNotifications: false,
    remoteVolumeKeys: false,
    showNextTrack: false,
    sidebarCover: false,
    lyricsCaption: false,
    barSignalPath: "theme",
    controls: "theme",
    icons: "theme",
    nowPlayingBackground: "theme",
    coverShape: "theme",
    nowPlayingPanel: null,
    libraryTree: { open: false, playlists: false, folders: [] },
    trackRows: "normal",
    lyricsSize: "normal",
    hiddenBarButtons: [],
  },
  nowPlayingPanel: null,
  systemDark: systemDark?.matches ?? false,
});

/** Choices offered for animations (gitea#351). */
export const MOTIONS: Motion[] = ["system", "reduced", "full"];

function applyMotion() {
  const reduced = motionReduced(ui.settings.motion, reducedMotion?.matches ?? false);
  document.documentElement.dataset.motion = reduced ? "reduced" : "full";
}

/** Comfort options (#529), read by the styles of `TrackRow` and `Lyrics`. */
function applyComfort() {
  const { dataset } = document.documentElement;
  const { trackRows, lyricsSize } = ui.settings;
  // A lower row is hard to touch: never on a phone.
  if (trackRows === "normal" || platform.mobile) delete dataset.trackRows;
  else dataset.trackRows = trackRows;
  if (lyricsSize === "normal") delete dataset.lyricsSize;
  else dataset.lyricsSize = lyricsSize;
}

/** Color of the current cover, `null` without a track or a color. */
let coverColor: string | null = null;

/** The inline style of <html> wins over the theme's tokens; with no accent chosen, or no color in the
 *  cover it follows (#528), it is removed to fall back to the theme's. */
function applyAccent() {
  const { style } = document.documentElement;
  const backgrounds = accentBackgrounds(ui.settings.theme);
  const chosen = currentAccent();
  const accent =
    chosen === COVER_ACCENT ? coverColor && coverAccent(coverColor, backgrounds) : chosen;
  const tokens = accent ? accentTokens(accent, backgrounds) : null;
  for (const name of ACCENT_TOKENS) {
    if (tokens) style.setProperty(name, tokens[name]);
    else style.removeProperty(name);
  }
}

/** The cover of the current track changed: its color goes to the themes (`--album`), and to the accent
 *  that follows it (#528). */
export function followCover(color: string | null | undefined) {
  coverColor = color ?? null;
  setAlbumColor(color);
  if (currentAccent() === COVER_ACCENT) applyAccent();
}

function apply() {
  const root = document.documentElement;
  // The family and its variant apart: what both share is written once, for `data-theme` alone (#513).
  const { family, scheme } = themeInfo(ui.settings.theme);
  root.dataset.theme = family;
  root.dataset.scheme = scheme;
  // Only when one is chosen (#527): the theme's rules for these parts apply without it.
  const { controls } = themeOptions();
  if (controls === "theme") delete root.dataset.controls;
  else root.dataset.controls = controls;
  applyMotion();
  applyComfort();
  applyAccent();
}

/** `ui.settings.theme` is always the theme that shows (#513): with the device's mode, its variant is found
 *  again here, at launch and when the device changes. The next save takes it along, none is made
 *  for it. */
function inMode(settings: UiSettings): UiSettings {
  const theme = themeInMode(settings, ui.systemDark);
  return theme === settings.theme ? settings : { ...settings, theme };
}

function followSystemMode() {
  ui.systemDark = systemDark?.matches ?? false;
  if (ui.settings.themeMode !== "system") return;
  ui.settings = inMode(ui.settings);
  apply();
}

/** `ui.settings` could not be read and holds the defaults: saving them would replace every setting
 *  (#350). */
let unread = false;

export async function initUi() {
  try {
    const settings = await commands.uiSettings();
    ui.settings = inMode(settings);
  } catch (e) {
    // Default values, until the first save reads them again.
    unread = true;
    console.warn("interface settings", e);
  }
  // Android: "Now playing" always opens on the cover, which a panel would replace.
  if (!platform.mobile) ui.nowPlayingPanel = ui.settings.nowPlayingPanel;
  apply();
  reducedMotion?.addEventListener("change", applyMotion);
  systemDark?.addEventListener("change", followSystemMode);
}

/** The saves, one at a time and in order (#271): each sends the whole settings, so two quick
 *  changes could otherwise reach the backend out of order, the older one written last. */
let saving: Promise<void> = Promise.resolve();
let nextGen = 0;
const latestGen: Partial<Record<keyof UiSettings, number>> = {};
const pendingBase: Partial<UiSettings> = {};

/** Runs UI settings saves one at a time, in order (#271), without poisoning the chain on error.
 *  Inside, wait for the answer **before** naming `ui.settings`: in `ui.settings.x = await …`, the
 *  object is read first, and `updateUiSettings` may replace it meanwhile (#291). */
export function serializeUiSave<T>(fn: () => Promise<T>): Promise<T> {
  const next = saving.then(fn);
  saving = next.then(
    () => {},
    () => {},
  );
  return next;
}

/**
 * Applies `change` at once (`reapply` redraws what it affects), then saves the settings. A
 * refused save undoes its own fields only, back to the last persisted baseline when no newer
 * change replaced them (handling consecutive failures and ABA toggles without `JSON.stringify`).
 */
export function updateUiSettings(change: Partial<UiSettings>, reapply?: () => void): Promise<void> {
  const before = ui.settings;
  const gen = ++nextGen;
  const keys = Object.keys(change) as (keyof UiSettings)[];
  for (const key of keys) {
    if (!(key in pendingBase)) {
      Object.assign(pendingBase, { [key]: before[key] });
    }
    latestGen[key] = gen;
  }
  ui.settings = { ...before, ...change };
  reapply?.();
  return serializeUiSave(async () => {
    let read: UiSettings | null = null;
    try {
      read = await readAgain();
      const sent = { ...ui.settings };
      await commands.setUiSettings(sent);
      for (const key of Object.keys(pendingBase) as (keyof UiSettings)[]) {
        if (latestGen[key] === gen) {
          delete pendingBase[key];
        } else {
          Object.assign(pendingBase, { [key]: sent[key] });
        }
      }
    } catch (e) {
      const undone = { ...ui.settings };
      let changed = false;
      // The mode alone was sent, and the settings just read took its variant: back to the theme read,
      // unless another one was picked meanwhile.
      if (read && latestGen.themeMode === gen && (latestGen.theme ?? 0) < gen) {
        undone.theme = read.theme;
      }
      for (const key of keys) {
        if (latestGen[key] === gen) {
          Object.assign(undone, { [key]: pendingBase[key] });
          delete pendingBase[key];
          changed = true;
        }
      }
      if (changed) {
        ui.settings = undone;
        reapply?.();
      }
      throw e;
    }
  });
}

/** `mine`, changed from the default `base`, on top of what was `saved`: an accent or a favorite theme
 *  chosen meanwhile joins the others instead of replacing them. The defaults hold no entry that could
 *  have been removed. */
function rebase(base: unknown, mine: unknown, saved: unknown): unknown {
  if (Array.isArray(mine) && Array.isArray(saved)) {
    return [...saved, ...mine.filter((v) => !saved.includes(v))];
  }
  if (mine && saved && base && typeof mine === "object") {
    const before = base as Record<string, unknown>;
    const changed = Object.entries(mine).filter(([k, v]) => v !== before[k]);
    return { ...saved, ...Object.fromEntries(changed) };
  }
  return mine;
}

/** Before a save that sends what the UI holds, the settings that could not be read at launch, under
 *  the changes made since. Returns what was read, `null` if there was no need; fails if they still
 *  cannot be read. */
async function readAgain(): Promise<UiSettings | null> {
  if (!unread) return null;
  // In the mode saved with it: what a refused save goes back to is what would have shown (#540).
  const read = inMode(await commands.uiSettings());
  unread = false;
  const changed = Object.keys(pendingBase) as (keyof UiSettings)[];
  const kept = Object.fromEntries(
    changed.map((key) => [key, rebase(pendingBase[key], ui.settings[key], read[key])]),
  );
  // What a refused save goes back to.
  for (const key of changed) Object.assign(pendingBase, { [key]: read[key] });
  ui.settings = inMode({ ...read, ...kept });
  apply();
  return read;
}

/** After a sign-in: another account's pins, sorts and open folders were cleared by the backend (#408).
 *  Those held here would go back with the next save, which sends the whole settings. */
export function reloadAccountSettings(): Promise<void> {
  return serializeUiSave(async () => {
    const { pins, sorts, libraryTree } = await commands.uiSettings();
    ui.settings.pins = pins;
    ui.settings.sorts = sorts;
    if ("libraryTree" in pendingBase) {
      // Library or Playlists opened or closed meanwhile: saved after this, with the folders read here,
      // not those of the former account. A refused save goes back to what was read.
      ui.settings.libraryTree = { ...ui.settings.libraryTree, folders: libraryTree.folders };
      pendingBase.libraryTree = libraryTree;
    } else {
      ui.settings.libraryTree = libraryTree;
    }
  });
}

/** Interface animations (gitea#351), applied right away. */
export async function setMotion(motion: Motion) {
  if (motion === ui.settings.motion) return;
  await updateUiSettings({ motion }, applyMotion);
}

/** The mode stays, unless the other variant of a pair was asked for by its name (#513). */
export function setTheme(theme: Theme) {
  const themeMode = modeWith(theme, modeOf(ui.settings), ui.systemDark);
  return updateUiSettings({ theme, themeMode }, apply);
}

/** Light, dark or the device's mode (#513): the theme takes the variant of that mode, if it has one. */
export async function setThemeMode(themeMode: ThemeMode) {
  if (themeMode === ui.settings.themeMode) return;
  const theme = themeInMode({ theme: ui.settings.theme, themeMode }, ui.systemDark);
  // Settings not read at launch (#350): the variant would be that of the default theme and replace the
  // saved one. The mode alone, and `readAgain` finds the variant. A theme that stays is no change either.
  const change = unread || theme === ui.settings.theme ? { themeMode } : { theme, themeMode };
  await updateUiSettings(change, apply);
}

/** What the gallery is showing: light or dark, the device's mode included. */
export function shownScheme(): Scheme {
  return schemeIn(modeOf(ui.settings), ui.systemDark);
}

/** What a theme shows when nothing was chosen, for it or for all of them. */
const DEFAULT_OPTIONS: ThemeOptions = {
  barSignalPath: "theme",
  showNextTrack: false,
  sidebarCover: false,
  controls: "theme",
  icons: "theme",
  nowPlayingBackground: "theme",
  coverShape: "theme",
};

/** The choices a theme follows until one of its own is made; before #513, every theme had them. */
function commonOptions(): ThemeOptions {
  const {
    barSignalPath,
    showNextTrack,
    sidebarCover,
    controls,
    icons,
    nowPlayingBackground,
    coverShape,
  } = ui.settings;
  return {
    barSignalPath,
    showNextTrack,
    sidebarCover,
    controls,
    icons,
    nowPlayingBackground,
    coverShape,
  };
}

/** Choices of the theme in use (#513), shared by its light and dark variants. */
export function themeOptions(): ThemeOptions {
  return ui.settings.themeOptions[familyOf(ui.settings.theme)] ?? commonOptions();
}

/** Weight of the icons: the one chosen for the theme in use (#527), otherwise its own. */
export function iconFamily(): IconFamily {
  const { icons } = themeOptions();
  return icons === "theme" ? iconFamilyOf(ui.settings.theme) : icons;
}

/** Behind "Now playing" (#530), in the theme in use. */
export function nowPlayingBackground(): NowPlayingBackground {
  return backgroundShown(themeOptions().nowPlayingBackground, ui.settings.theme);
}

/** For the theme in use only: signal path and next track (#512, #444) of the player bar, cover in the
 *  sidebar (#470), controls and icons (#527, #572), background of "Now playing" (#530) and cover shape
 *  (#571). */
export async function setThemeOptions(change: Partial<ThemeOptions>) {
  const before = themeOptions();
  const own = { ...before, ...change };
  if ((Object.keys(own) as (keyof ThemeOptions)[]).every((key) => own[key] === before[key])) return;
  const family = familyOf(ui.settings.theme);
  await updateUiSettings({ themeOptions: { ...ui.settings.themeOptions, [family]: own } }, apply);
}

/** Gives the choices of the theme in use to every theme, and returns what undoes it. */
export async function applyOptionsToAll(): Promise<() => Promise<void>> {
  // Settings not read at launch (#350): the defaults are neither what to copy nor what to go back to.
  await serializeUiSave(readAgain);
  const before = { ...commonOptions(), themeOptions: ui.settings.themeOptions };
  // The background that shows (#530): one this theme does not offer stays out of sight.
  const shown = { ...themeOptions(), nowPlayingBackground: nowPlayingBackground() };
  await updateUiSettings({ ...shown, themeOptions: {} }, apply);
  return () => updateUiSettings(before, apply);
}

/** What a reset goes back to. A phone keeps the choices that only count on desktop, which it does not
 *  show: a settings backup may have brought them (#527). */
function resetOptions(): Partial<ThemeOptions> {
  if (!platform.mobile) return DEFAULT_OPTIONS;
  const { controls, icons, nowPlayingBackground, coverShape } = DEFAULT_OPTIONS;
  return { controls, icons, nowPlayingBackground, coverShape };
}

/** The theme in use has nothing to reset. Judged on the background that shows (#530): one it does not
 *  offer is out of sight. */
export function themeOptionsUntouched(): boolean {
  const shown = { ...themeOptions(), nowPlayingBackground: nowPlayingBackground() };
  const defaults = resetOptions();
  return (Object.keys(defaults) as (keyof ThemeOptions)[]).every(
    (key) => shown[key] === defaults[key],
  );
}

/** Puts the theme in use, and no other, back to its defaults (#569), and returns what undoes it. They
 *  are saved as its own choices: without an entry, it would follow the common ones, which "apply to all
 *  themes" may have changed. */
export async function resetThemeOptions(): Promise<() => Promise<void>> {
  // Settings not read at launch (#350), as in `applyOptionsToAll`. Otherwise no wait: the button must
  // turn inactive at once.
  if (unread) await serializeUiSave(readAgain);
  const family = familyOf(ui.settings.theme);
  const before = ui.settings.themeOptions[family];
  await setThemeOptions(resetOptions());
  return () => {
    // Another theme may have been chosen or changed meanwhile: only this one goes back.
    const themeOptions = { ...ui.settings.themeOptions };
    if (before) themeOptions[family] = before;
    else delete themeOptions[family];
    return updateUiSettings({ themeOptions }, apply);
  };
}

/** Color chosen for the current theme (gitea#250), or `COVER_ACCENT`; `null`: the theme's own. */
export function currentAccent(): string | null {
  return ui.settings.accents[ui.settings.theme] ?? null;
}

/** For the current theme only; `null`: back to the theme's accent. */
export function setAccent(accent: string | null) {
  const accents = { ...ui.settings.accents };
  if (accent) accents[ui.settings.theme] = accent;
  else delete accents[ui.settings.theme];
  return updateUiSettings({ accents }, apply);
}

/** Adds a theme family to the favorites or removes it (gitea#390). */
export function toggleFavoriteTheme(family: Theme) {
  return updateUiSettings({
    favoriteThemes: toggleFavorite(ui.settings.favoriteThemes, family),
  });
}

/** Discord presence (gitea#215), applied at once by the backend. */
export function setDiscord(discord: boolean) {
  return updateUiSettings({ discord });
}

/** Switches read by the backend: automatic updates, Jam (gitea#452), new release notifications
 * (gitea#435). */
export function setUiToggle(
  key: "autoUpdates" | "jam" | "releaseNotifications" | "remoteVolumeKeys",
  value: boolean,
) {
  return updateUiSettings({ [key]: value });
}

/** Easter eggs (gitea#399): the date and the searches read them again at once. */
export function setEasterEggs(easterEggs: boolean) {
  return updateUiSettings({ easterEggs });
}

/** The current line of the lyrics above the player bar (#474, desktop). */
export function setLyricsCaption(lyricsCaption: boolean) {
  return updateUiSettings({ lyricsCaption });
}

/** Choices offered for the rows of the track lists (#529, desktop). */
export const TRACK_ROWS: TrackRows[] = ["normal", "compact"];

export async function setTrackRows(trackRows: TrackRows) {
  if (trackRows === ui.settings.trackRows) return;
  await updateUiSettings({ trackRows }, applyComfort);
}

/** Choices offered for the lyrics of "Now playing" (#529). */
export const LYRICS_SIZES: LyricsSize[] = ["small", "normal", "large"];

export async function setLyricsSize(lyricsSize: LyricsSize) {
  if (lyricsSize === ui.settings.lyricsSize) return;
  await updateUiSettings({ lyricsSize }, applyComfort);
}

/** Buttons the player bar can do without (#529, desktop), in its order. */
export const BAR_BUTTONS: BarButton[] = ["suggestions", "sleepTimer", "miniPlayer"];

export const barButtonShown = (button: BarButton) => !ui.settings.hiddenBarButtons.includes(button);

export function setBarButtonShown(button: BarButton, shown: boolean) {
  const others = ui.settings.hiddenBarButtons.filter((b) => b !== button);
  return updateUiSettings({ hiddenBarButtons: shown ? others : [...others, button] });
}

/** Opens or closes the panels of "Now playing", which come back at the next launch (#473, desktop).
 *  A refused save only means that they will not. */
export async function setNowPlayingPanel(nowPlayingPanel: NowPlayingPanel | null) {
  ui.nowPlayingPanel = nowPlayingPanel;
  if (platform.mobile) return;
  await updateUiSettings({ nowPlayingPanel }).catch((e) => console.warn("panel not saved", e));
}

/** The lyrics in "Now playing", beside the queue if it was open there (#474). */
export function openLyricsPanel() {
  const panel = ui.nowPlayingPanel;
  if (panel === "lyrics" || panel === "both") return;
  // `both` shows the lyrics alone when the window is too narrow for two panels.
  void setNowPlayingPanel(panel === "queue" ? "both" : "lyrics");
}

/** What is open in the library tree of the sidebar (#469, desktop). */
export function setLibraryTree(libraryTree: LibraryTree) {
  return updateUiSettings({ libraryTree });
}

/** Content filter (gitea#368), applied by the backend to the lists loaded afterwards. */
export function setContentFilter(content: ContentFilter) {
  return updateUiSettings({ content });
}

/** Global shortcuts (gitea#413): registered by the backend, which then reports those it could
 *  not take (`globalShortcutsStatus`). */
export function setGlobalShortcuts(globalShortcuts: GlobalShortcuts) {
  return updateUiSettings({ globalShortcuts });
}

/** "Close the window" setting (gitea#83), applied by the backend on close. */
export function setCloseAction(closeAction: CloseAction) {
  return updateUiSettings({ closeAction });
}

/** Interface sizes (gitea#337), the same as `zoom::LEVELS` on the Rust side. */
export const ZOOM_LEVELS = [80, 90, 100, 110, 125, 150];

/** Interface size, applied to the WebView's zoom by the backend. */
export async function setZoom(zoom: number) {
  if (zoom === ui.settings.zoom || !ZOOM_LEVELS.includes(zoom)) return;
  await updateUiSettings({ zoom });
}

/** Ctrl + "+" / "-" shortcuts: next level; 0 goes back to 100 %. */
export function stepZoom(step: -1 | 0 | 1): Promise<void> {
  if (step === 0) return setZoom(100);
  const i = ZOOM_LEVELS.indexOf(ui.settings.zoom);
  const next = ZOOM_LEVELS[Math.min(ZOOM_LEVELS.length - 1, Math.max(0, (i < 0 ? 2 : i) + step))];
  return setZoom(next);
}

/** Saves the order and hiding of the home sections, as shown. */
export function saveHomeLayout(sections: Pick<HomeSection, "key" | "hidden">[]): Promise<void> {
  // Keeps the local copy of the layout current: `setUiSettings` sends the whole object.
  return serializeUiSave(async () => {
    const home = await commands.setHomeLayout(sections.map(({ key, hidden }) => ({ key, hidden })));
    ui.settings.home = home;
  });
}

export function setHomeFeatured(shown: boolean): Promise<void> {
  return serializeUiSave(async () => {
    const home = await commands.setHomeFeatured(shown);
    ui.settings.home = home;
  });
}

export function resetHomeLayout(): Promise<void> {
  return serializeUiSave(async () => {
    const home = await commands.resetHomeLayout();
    ui.settings.home = home;
  });
}

/** Identity of a pin (list key): two pins with the same key are the same pin. */
export function pinKey(pin: Pin): string {
  if (pin.kind === "playlist") return `playlist:${pin.uuid}`;
  if (pin.kind === "album") return `album:${pin.id}`;
  if (pin.kind === "mix") return `mix:${pin.id}`;
  if (pin.kind === "smart") return `smart:${pin.list}`;
  if (pin.kind === "customSmart") return `customSmart:${pin.id}`;
  return pin.kind;
}

const samePin = (a: Pin, b: Pin) => pinKey(a) === pinKey(b);

/** Driving mode tiles (gitea#193): the first pins, 8 at most on Android. */
export const MAX_DRIVE_TILES = 8;

export function isPinned(pin: Pin): boolean {
  return ui.settings.pins.some((p) => samePin(p, pin));
}

/** Saves what `change` makes of the pins, read when its turn comes: two quick changes add up
 *  instead of the second dropping the first (#291). `null`: nothing to save. */
function savePins(change: (pins: Pin[]) => Pin[] | null): Promise<void> {
  return serializeUiSave(async () => {
    // The whole list is sent. The home layout and the sorts are not: the backend changes its own.
    await readAgain();
    const wanted = change(ui.settings.pins);
    if (!wanted) return;
    const pins = await commands.setPins(wanted);
    ui.settings.pins = pins;
  });
}

/** What `togglePin` did: `unchanged`, an earlier click had already done it; `full`, no room. */
export type PinChange = "changed" | "unchanged" | "full";

/** Pins at the end of the sidebar (or of the driving mode tiles), or unpins.
 *  `limit`: number of pins past which adding is refused (`full`). */
export async function togglePin(pin: Pin, limit = Infinity): Promise<PinChange> {
  // Pin or unpin: what the user saw when they clicked.
  const unpin = isPinned(pin);
  let change: PinChange = "unchanged";
  await savePins((pins) => {
    // Already done by an earlier click: nothing to save.
    if (pins.some((p) => samePin(p, pin)) !== unpin) return null;
    if (!unpin && pins.length >= limit) {
      change = "full";
      return null;
    }
    change = "changed";
    return unpin ? pins.filter((p) => !samePin(p, pin)) : [...pins, pin];
  });
  return change;
}

/** Moves a pin one place up (`-1`) or down (`1`). */
export async function movePin(pin: Pin, delta: -1 | 1) {
  await savePins((current) => {
    const pins = [...current];
    const from = pins.findIndex((p) => samePin(p, pin));
    const to = from + delta;
    if (from < 0 || to < 0 || to >= pins.length) return null;
    [pins[from], pins[to]] = [pins[to], pins[from]];
    return pins;
  });
}

/** Puts a pin right before another one, `null`: at the end (#505). Already pinned, it moves there.
 *  A neighbor rather than an index, which an earlier change still on its way would shift. */
export async function placePin(pin: Pin, before: Pin | null) {
  await savePins((current) => {
    if (before && samePin(pin, before)) return null;
    const moved = current.find((p) => samePin(p, pin));
    const pins = current.filter((p) => p !== moved);
    const at = before ? pins.findIndex((p) => samePin(p, before)) : -1;
    pins.splice(at < 0 ? pins.length : at, 0, moved ?? pin);
    return moved && pins.every((p, i) => p === current[i]) ? null : pins;
  });
}

/** Copies the current title of a pinned playlist (renamed since it was pinned). */
export async function refreshPinTitle(uuid: string, title: string) {
  await savePins((pins) => {
    const stale = pins.some((p) => p.kind === "playlist" && p.uuid === uuid && p.title !== title);
    if (!stale) return null;
    return pins.map((p) => (p.kind === "playlist" && p.uuid === uuid ? { ...p, title } : p));
  });
}

/** Copies the current title of a pinned custom smart playlist (renamed since it was pinned). */
export async function refreshCustomSmartPinTitle(id: string, title: string) {
  await savePins((pins) => {
    const stale = pins.some((p) => p.kind === "customSmart" && p.id === id && p.title !== title);
    if (!stale) return null;
    return pins.map((p) => (p.kind === "customSmart" && p.id === id ? { ...p, title } : p));
  });
}

/** Remembered sort of a list (playlist uuid or `likedTracks`, gitea#93), otherwise `fallback`. */
export function listSort(list: string, fallback: TrackSort): TrackSort {
  const saved = ui.settings.sorts.find((s) => s.list === list);
  return saved ? { key: saved.key, descending: saved.descending } : fallback;
}

/** Remembers the chosen sort; the backend forgets the default sort. */
export function saveListSort(list: string, sort: TrackSort): Promise<void> {
  return serializeUiSave(async () => {
    const sorts = await commands.setListSort(list, sort);
    ui.settings.sorts = sorts;
  });
}
