// Settings in the mock backend: UI settings, language, updates, logs, and the app and system
// commands.

import { emit, fx, params, previewPlatform, type Handlers } from "./core";
import type {
  DiscordAccount,
  Lang,
  LanguagePref,
  LyricsSide,
  Theme,
  TrackSort,
  UiSettings,
} from "../ipc";

let pinShortcutParam = params.has("pinshortcut");

// `?discord=accounts`: presence on, with several accounts to choose from (#498).
let discordAccounts: DiscordAccount[] =
  params.get("discord") === "accounts"
    ? [
        { id: "1", name: "Sam", username: "sam.listens", on: true },
        // Same display name: only the username tells them apart.
        { id: "2", name: "Sam", username: "sam.office", on: false },
        { id: "3", name: "arRPC", username: "arrpc", on: false },
      ]
    : [];

export let ui: UiSettings = {
  theme: (params.get("theme") as Theme) ?? "seaglass",
  // `?mode=light|dark|system`: mode chosen in Settings › Themes (#513).
  themeMode: params.get("mode") as UiSettings["themeMode"],
  themeOptions: {},
  home: { order: [], hidden: [], featuredHidden: false },
  // The fixtures' playlist and the liked tracks, to show the "Pinned" section; `?pins=none`: no pin.
  pins:
    params.get("pins") === "none"
      ? []
      : [
          { kind: "playlist", uuid: fx.playlist.playlist.uuid, title: fx.playlist.playlist.title },
          { kind: "likedTracks" },
        ],
  // `?accent=ff5c8a`: custom accent color of the theme shown; `?accent=cover`: that of the cover (#528).
  accents: params.get("accent")
    ? {
        [(params.get("theme") as Theme) ?? "seaglass"]:
          params.get("accent") === "cover" ? "cover" : `#${params.get("accent")}`,
      }
    : {},
  // `?favorites=alloy,terminal`: favorite themes (gitea#390).
  favoriteThemes: (params.get("favorites")?.split(",") ?? []) as Theme[],
  // `?lang=en`: interface in English.
  language: (params.get("lang") as LanguagePref) ?? "system",
  // `?tray=1`: closing the window hides it in the notification area (gitea#83).
  closeAction: params.has("tray") ? "tray" : "quit",
  // `?discord=1`: Discord presence on (gitea#215).
  discord: params.has("discord"),
  sorts: [],
  zoom: 100,
  // `?motion=reduced|full`: animations reduced or forced (gitea#351).
  motion: (params.get("motion") as UiSettings["motion"]) ?? "system",
  // `?eggs=off`: easter eggs off (gitea#399); `?date=` and `?egg=` in `lib/eggs/`.
  easterEggs: params.get("eggs") !== "off",
  // `?explicit=hide`: explicit content hidden (gitea#368); `?ai=show`: AI-generated music shown
  // (gitea#369). The mock backend does not filter.
  content: { hideExplicit: params.get("explicit") === "hide", hideAi: params.get("ai") !== "show" },
  // `?hotkeys=1`: global shortcuts on (gitea#413); `?hotkeys=taken`: the first one is taken.
  globalShortcuts: {
    enabled: params.has("hotkeys"),
    bindings: {
      playPause: "Ctrl+Alt+Space",
      next: "Ctrl+Alt+ArrowRight",
      previous: "Ctrl+Alt+ArrowLeft",
      volumeUp: "Ctrl+Alt+ArrowUp",
      volumeDown: "Ctrl+Alt+ArrowDown",
      like: "Ctrl+Alt+KeyL",
      showWindow: "Ctrl+Alt+KeyS",
    },
  },
  // `?autoupdates=off`: periodic check off; `?jam=off`: Jam hidden (gitea#452).
  autoUpdates: params.get("autoupdates") !== "off",
  jam: params.get("jam") !== "off",
  releaseNotifications: false,
  remoteVolumeKeys: false,
  nowPlayingPanel: null,
  // `?nexttrack=1`: the next track in the player bar (#444).
  showNextTrack: params.has("nexttrack"),
  // `?sidebarcover=1`: the cover of the current track in the sidebar (#470).
  sidebarCover: params.has("sidebarcover"),
  // `?lyricscaption=1`: the current line of the lyrics above the player bar (#474).
  lyricsCaption: params.has("lyricscaption"),
  // `?barsignal=detailed|compact`: signal path of the player bar, in any theme (#512).
  barSignalPath: (params.get("barsignal") as UiSettings["barSignalPath"]) ?? "theme",
  // `?controls=thin|thick|segments|handle|wave|console|dots`: play button, progress bar and volume,
  // in any theme; `?icons=light|regular|bold`: weight of the icons (#527, #572).
  controls: (params.get("controls") as UiSettings["controls"]) ?? "theme",
  icons: (params.get("icons") as UiSettings["icons"]) ?? "theme",
  // `?npbackground=cover|plain`: behind "Now playing", in any theme (#530).
  nowPlayingBackground:
    (params.get("npbackground") as UiSettings["nowPlayingBackground"]) ?? "theme",
  // `?covershape=square|round|vinyl`: shape of the cover in "Now playing", in any theme (#571).
  coverShape: (params.get("covershape") as UiSettings["coverShape"]) ?? "theme",
  // `?tree=1`: library tree of the sidebar open, down to the folder of `?folders=1` (#469).
  libraryTree: {
    open: params.has("tree"),
    playlists: params.has("tree"),
    folders: params.has("tree") ? ["f0000000-0000-4000-8000-000000000001"] : [],
  },
  // `?rows=compact`: lower rows in the track lists; `?lyricssize=small|large`: lyrics of "Now playing";
  // `?hidebuttons=suggestions,sleepTimer,miniPlayer`: taken out of the player bar (#529).
  trackRows: (params.get("rows") as UiSettings["trackRows"]) ?? "normal",
  lyricsSize: (params.get("lyricssize") as UiSettings["lyricsSize"]) ?? "normal",
  hiddenBarButtons: (params.get("hidebuttons")?.split(",").filter(Boolean) ??
    []) as UiSettings["hiddenBarButtons"],
};

/** Website demo (#28): the appearance choices are kept between visits, in the browser. */
const DEMO_UI_KEY = "seaglass-demo-ui";
/** Each with its URL parameters, which win over the choice kept. */
const DEMO_UI_FIELDS: [keyof UiSettings, ...string[]][] = [
  ["theme", "theme"],
  // A mode kept would show the other variant of the theme asked for.
  ["themeMode", "mode", "theme"],
  // The choices of a theme hide the common ones, which these parameters set.
  [
    "themeOptions",
    "nexttrack",
    "sidebarcover",
    "barsignal",
    "controls",
    "icons",
    "npbackground",
    "covershape",
  ],
  ["accents", "accent"],
  ["favoriteThemes", "favorites"],
  ["language", "lang"],
  ["motion", "motion"],
  ["zoom", "zoom"],
  ["showNextTrack", "nexttrack"],
  ["sidebarCover", "sidebarcover"],
  ["lyricsCaption", "lyricscaption"],
  ["barSignalPath", "barsignal"],
  ["controls", "controls"],
  ["icons", "icons"],
  ["nowPlayingBackground", "npbackground"],
  ["coverShape", "covershape"],
  ["libraryTree", "tree"],
  ["trackRows", "rows"],
  ["lyricsSize", "lyricssize"],
  ["hiddenBarButtons", "hidebuttons"],
];
if (__DEMO__) {
  try {
    const saved = JSON.parse(localStorage.getItem(DEMO_UI_KEY) ?? "{}") as Partial<UiSettings>;
    for (const [field, ...names] of DEMO_UI_FIELDS) {
      const asked = names.some((name) => params.has(name));
      if (saved[field] !== undefined && !asked) ui = { ...ui, [field]: saved[field] };
    }
  } catch {
    // Storage blocked or unreadable: the defaults stay.
  }
}
export function saveDemoUi() {
  try {
    const kept = Object.fromEntries(DEMO_UI_FIELDS.map(([field]) => [field, ui[field]]));
    localStorage.setItem(DEMO_UI_KEY, JSON.stringify(kept));
  } catch {
    // Storage blocked: the choices only last for the visit.
  }
}

/** "System" in the mock backend: the browser's language. */
export function effectiveLanguage(pref: LanguagePref): Lang {
  if (pref !== "system") return pref;
  return navigator.language.startsWith("fr") ? "fr" : "en";
}

let autostart = params.has("autostart");
let fullscreen = params.has("fullscreen");
let miniOnTop = true;
const miniLyricsParam = params.get("minilyrics");
let miniLyrics: LyricsSide | null =
  miniLyricsParam === "above" || miniLyricsParam === "below" ? miniLyricsParam : null;

let mockDownloaded = params.get("update") !== "download";

function mockUpdate() {
  return params.has("update")
    ? {
        version: "0.5.0",
        currentVersion: "0.4.4",
        notes: ["- Installeur Windows", "- Mises à jour automatiques"].join("\n"),
        // Android: offered before it is downloaded, with the APK's size.
        ...(params.get("platform") === "android" ? { size: 41_200_000 } : {}),
      }
    : null;
}

let notificationTaken = false;

export const settingsHandlers: Handlers = {
  // `?updates=none`: app built without an update server (gitea#452). Otherwise the GitHub release
  // address the published builds use (#141), long enough to show wrapping on a phone (#148).
  update_server: () =>
    params.get("updates") === "none"
      ? null
      : "https://github.com/BeBanana1/Seaglass/releases/latest/download",
  ui_settings: () => ui,
  // `?update=1`: simulates an update ready to install.
  update_status: () => (mockDownloaded ? mockUpdate() : null),
  // `?refused=unverified` (`offline`, `incomplete`, `blocked`): Android refuses it (#367).
  install_update: () => {
    const reason = params.get("refused");
    if (reason) emit("update-refused", reason);
    return null;
  },
  // `?updates=manual`: Linux outside an AppImage, no automatic update (gitea#314).
  updates_available: () => params.get("updates") !== "manual",
  // Without `?update=1`, the app is "up to date". `?update=download`: as on desktop (gitea#187),
  // the answer comes before the installer, `update-ready` 2 s later.
  check_for_updates: () => {
    const u = mockUpdate();
    if (u && !mockDownloaded) {
      setTimeout(() => {
        mockDownloaded = true;
        emit("update-ready", u);
      }, 2000);
      return { ...u, downloading: true };
    }
    if (u) emit("update-ready", u);
    return u;
  },
  set_ui_settings: ({ settings }) => {
    // Svelte proxy: copied through JSON (see the pins in docs/interface.md).
    ui = JSON.parse(JSON.stringify(settings)) as UiSettings;
  },
  language: () => effectiveLanguage(ui.language),
  set_language: ({ language }) => {
    ui.language = language as LanguagePref;
    return effectiveLanguage(ui.language);
  },
  set_home_layout: ({ sections }) => {
    const list = sections as { key: string; hidden: boolean }[];
    ui.home = {
      ...ui.home,
      order: list.map((s) => s.key),
      hidden: list.filter((s) => s.hidden).map((s) => s.key),
    };
    return ui.home;
  },
  set_home_featured: ({ shown }) => (ui.home = { ...ui.home, featuredHidden: !shown }),
  open_project_page: ({ page }) => {
    // Website demo (#28): the real links, in a new tab.
    if (__DEMO__) {
      const repo = "https://github.com/BeBanana1/Seaglass";
      const url = {
        website: "https://seaglass.bebanana.ch/",
        repo,
        newIssue: `${repo}/issues/new/choose`,
        clientId: `${repo}#tidal-client-identifiers`,
        androidVerification: "https://seaglass.bebanana.ch/install/#android-developer-verification",
      }[String(page)];
      if (url) window.open(url, "_blank", "noopener");
    } else console.info("open_project_page", page);
    return null;
  },
  // TIDAL Rewind (#129): the generic page (the personal link is only known to the backend).
  open_rewind: () => {
    if (__DEMO__) window.open("https://rewind.tidal.com/", "_blank", "noopener");
    else console.info("open_rewind");
    return null;
  },
  // gitea#192: `?crash=1` simulates a crash on the previous launch (toast and report).
  take_crash_notice: () => params.get("crash") === "1",
  last_crash_report: () =>
    params.get("crash") === "1"
      ? '# Seaglass crash report\n\npanic in thread "main": example\n'
      : null,
  changelog: () => [
    {
      version: "0.5.12",
      published: null,
      entries: ["Journal des versions dans Réglages › À propos (#340)."],
    },
    {
      version: "0.5.11",
      published: "2026-11-11",
      entries: ["Taille de l'interface réglable avec `Ctrl` + « + » (#337)."],
    },
  ],
  current_log: () => "2026-11-11T10:00:00Z  INFO seaglass_lib: Seaglass (aperçu)\n",
  open_log_dir: () => null,
  // gitea#330: simulated progress over three playlists.
  export_library: async () => {
    for (let done = 0; done <= 3; done++) {
      emit("library-export", { done, total: 3 });
      await new Promise((r) => setTimeout(r, 400));
    }
    return {
      dir: "C:\\Users\\aperçu\\Documents\\Seaglass\\export-2026-11-12-182600",
      tracks: 120,
      albums: 14,
      artists: 9,
      playlists: 3,
      plays: 4210,
      failed: [],
      truncated: false,
    };
  },
  cancel_library_export: () => null,
  export_settings: () => JSON.stringify({ format: "seaglass-settings", version: 1, ui }, null, 2),
  import_settings: () => ({ applied: ["ui.theme"], ignored: ["playback.wifiQuality"] }),
  reset_home_layout: () => (ui.home = { order: [], hidden: [], featuredHidden: false }),
  // JSON copy: the UI sends Svelte proxies, which `structuredClone` refuses.
  set_pins: ({ pins }) => (ui.pins = JSON.parse(JSON.stringify(pins))),
  // Like the backend: newest first, and the list's default sort is not stored.
  set_list_sort: ({ list, sort }) => {
    const id = list as string;
    const next = sort as TrackSort | null;
    const newest = ["likedTracks", "libraryAlbums", "libraryArtists", "laterCards"].includes(id);
    const fallback = newest ? "added:true" : "position:false";
    ui.sorts = (ui.sorts ?? []).filter((s) => s.list !== id);
    if (next && `${next.key}:${next.descending}` !== fallback) {
      ui.sorts.unshift({ list: id, key: next.key, descending: next.descending });
    }
    return ui.sorts;
  },
  platform: previewPlatform,
  autostart_enabled: () => autostart,
  discord_available: () => true,
  discord_accounts: () => discordAccounts,
  set_discord_account: ({ id, on }) => {
    discordAccounts = discordAccounts.map((a) => (a.id === id ? { ...a, on: Boolean(on) } : a));
    emit("discord-accounts", discordAccounts);
  },
  lastfm_available: () => true,
  exclusive_support: () => (params.get("platform") === "macos" ? "chosenDevice" : "anyDevice"),
  global_shortcuts_status: () => ({
    available: true,
    failed: ui.globalShortcuts.enabled && params.get("hotkeys") === "taken" ? ["playPause"] : [],
  }),
  // `?notification=1`: tap on the Android notification at launch (gitea#163, gitea#240), once.
  take_now_playing_request: () => {
    const asked = params.get("notification") === "1" && !notificationTaken;
    notificationTaken = true;
    return asked;
  },
  take_shared_link: () => null,
  // Driving mode (gitea#193): `?platform=android&drive=1` opens it at launch (`initialView`).
  take_drive_request: () => false,
  // Pin shortcut (gitea#335): `?platform=android&pinshortcut=1` plays the first pin.
  take_pin_request: () => {
    const pin = pinShortcutParam ? (ui.pins[0] ?? null) : null;
    pinShortcutParam = false;
    return pin;
  },
  keep_screen_on: () => null,

  // `?platform=android&links=1`: TIDAL links already handed to the app.
  link_handling: () =>
    params.get("platform") === "android" ? { enabled: params.get("links") === "1" } : null,
  open_link_settings: () => undefined,
  // The browser keeps its size: only the state changes (the button follows).
  fullscreen: () => fullscreen,
  set_fullscreen: ({ fullscreen: on }) => {
    fullscreen = Boolean(on);
    emit("fullscreen", fullscreen);
    return fullscreen;
  },
  // Outside Tauri there is a single page: the mini player is previewed with `?mini`.
  open_mini_player: () => undefined,
  close_mini_player: () => undefined,
  mini_player_on_top: () => miniOnTop,
  set_mini_player_on_top: ({ onTop }) => {
    miniOnTop = Boolean(onTop);
    return miniOnTop;
  },
  // The browser keeps its size: preview at 360 × 112, or 360 × 196 with the lyrics.
  mini_player_lyrics: () => miniLyrics,
  set_mini_player_lyrics: ({ open }) => {
    miniLyrics = open ? (miniLyricsParam === "above" ? "above" : "below") : null;
    emit("mini-player-lyrics", miniLyrics);
  },
  set_autostart: ({ enabled }) => {
    autostart = Boolean(enabled);
    return autostart;
  },
};
