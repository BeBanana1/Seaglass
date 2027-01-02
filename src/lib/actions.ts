// Single registry of the app's actions (gitea#412): the command palette lists them with
// their shortcut, and the keyboard shortcuts of `App.svelte` run them through `runAction`.
// An action added here appears in the palette; its shortcut, if it has one, is declared
// in `shortcut` (displayed text) and recognized in `shortcuts.ts` and `app/windowEvents.ts`.

import { commands, type ExclusiveSupport, type Repeat, type Theme } from "./ipc";
import { t } from "./i18n.svelte";
import { platform } from "./platform.svelte";
import { shortcutLabel } from "./shortcuts";
import { toggleSuggestions } from "./suggestions";
import { THEME_INFO } from "./themes";
import { player, stepVolume } from "./stores/player.svelte";
import { sleepScope } from "./stores/queue.svelte";
import { isLiked, toggleLike } from "./stores/likes.svelte";
import {
  back,
  canGoBack,
  canGoForward,
  current,
  forward,
  go,
  openSettings,
  replace,
  SETTINGS_SECTIONS,
  type LibraryTab,
  type Route,
  type SettingsSection,
} from "./stores/nav.svelte";
import { setLyricsCaption, setTheme, stepZoom, ui } from "./stores/ui.svelte";
import { toggleFullscreen } from "./stores/window.svelte";
import { pushToast } from "./stores/toasts.svelte";
import { playbackSettingsChanged } from "./stores/palette.svelte";
import { openWhatsNew, whatsNew } from "./stores/whatsNew.svelte";

export type ActionGroup = "go" | "playback" | "window" | "theme";

export interface Action {
  id: string;
  group: ActionGroup;
  /** Label in the current language (read when the palette opens). */
  label: () => string;
  keywords?: string[];
  /** Shortcut shown in the palette; a function if it depends on the language or the system. */
  shortcut?: string | (() => string);
  /** Offered only when true (signed in, desktop, track playing...). */
  available?: () => boolean;
  run: () => unknown;
}

/** What only `App.svelte` can do: its panels and the session state. */
export interface ActionContext {
  loggedIn: () => boolean;
  openNowPlaying: () => void;
  closeNowPlaying: () => void;
  toggleQueue: () => void;
}

let context: ActionContext = {
  loggedIn: () => false,
  openNowPlaying: () => {},
  closeNowPlaying: () => {},
  toggleQueue: () => {},
};

export function setActionContext(ctx: ActionContext) {
  context = ctx;
}

/** Outputs that exclusive mode can open on this machine (read once, desktop only). */
let exclusiveSupport: ExclusiveSupport = "unavailable";

export async function initActions() {
  if (platform.mobile) return;
  exclusiveSupport = await commands.exclusiveSupport().catch(() => "unavailable" as const);
}

const desktop = () => !platform.mobile;
const session = () => context.loggedIn();
const hasTrack = () => session() && !!player.currentTrack;

/** Opens "Now playing" through the shell context. */
export function openNowPlaying() {
  context.openNowPlaying();
}

/** Opens a page and closes "Now playing"; the same page is not stacked twice. */
export function open(route: Route) {
  context.closeNowPlaying();
  if (JSON.stringify(route) === JSON.stringify(current())) return;
  go(route);
}

function goAction(id: string, label: () => string, route: Route, keywords?: string[]): Action {
  return { id, group: "go", label, keywords, available: session, run: () => open(route) };
}

const LIBRARY_TABS: LibraryTab[] = ["mixes", "albums", "artists", "tracks", "later"];
/** What each settings tab holds, for a search by the name of a setting. */
const SETTINGS_KEYWORDS: Record<SettingsSection, string[]> = {
  themes: ["theme", "thème", "accent", "light", "clair", "dark", "sombre"],
  display: [
    "language",
    "langue",
    "zoom",
    "animations",
    "lyrics",
    "paroles",
    "comfort",
    "confort",
    "compact",
    "rows",
    "lignes",
    "buttons",
    "boutons",
  ],
  playback: ["quality", "qualité", "equalizer", "égaliseur"],
  connections: ["discord", "last.fm", "listenbrainz", "jam", "remote", "télécommande"],
  system: ["shortcuts", "raccourcis", "startup", "démarrage", "notifications"],
  data: ["export", "backup", "sauvegarde", "logs", "journal"],
  about: ["version", "updates", "mises à jour", "changelog"],
};
const REPEAT_NEXT: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
const SLEEP_MINUTES = [15, 30, 60];

async function toggleExclusive() {
  const settings = await commands.playbackSettings();
  if (exclusiveSupport === "chosenDevice" && !settings.audioDevice) {
    pushToast({ level: "info", message: t.palette.actions.exclusiveNeedsDevice });
    return;
  }
  const exclusive = !settings.exclusive;
  await commands.setPlaybackSettings({ ...settings, exclusive });
  playbackSettingsChanged.count++;
  pushToast({
    level: "info",
    message: exclusive ? t.palette.actions.exclusiveOn : t.palette.actions.exclusiveOff,
  });
}

function themeName(id: Theme): string {
  return t.settings.themes[id].name;
}

const a = () => t.palette.actions;

export const ACTIONS: Action[] = [
  // Pages
  goAction("go.home", () => a().home, { name: "home" }, ["home"]),
  goAction("go.feed", () => a().feed, { name: "feed" }, ["feed", "news"]),
  {
    id: "go.search",
    group: "go",
    label: () => a().search,
    keywords: ["search"],
    shortcut: "/",
    available: session,
    run: () => {
      context.closeNowPlaying();
      if (current().name !== "search") replace({ name: "search" });
      requestAnimationFrame(() =>
        document.querySelector<HTMLInputElement>('input[type="search"]')?.focus(),
      );
    },
  },
  goAction("go.library", () => a().library, { name: "library", tab: "playlists" }, [
    "library",
    "playlists",
  ]),
  ...LIBRARY_TABS.map((tab) =>
    goAction(
      `go.library.${tab}`,
      () => a().libraryTab(t.library.tabs[tab]),
      { name: "library", tab },
      ["library"],
    ),
  ),
  goAction("go.stats", () => a().stats, { name: "stats" }, ["stats"]),
  goAction("go.recap", () => a().recap, { name: "recap" }, [
    "recap",
    "wrapped",
    "rétrospective",
    "bilan",
  ]),
  {
    id: "go.settings",
    group: "go",
    label: () => a().settings,
    keywords: ["settings", "options", "preferences"],
    shortcut: () => shortcutLabel("settings"),
    run: () => {
      context.closeNowPlaying();
      openSettings();
    },
  },
  ...SETTINGS_SECTIONS.map((section): Action => ({
    id: `go.settings.${section}`,
    group: "go",
    label: () => a().settingsSection(t.settings.sections[section]),
    keywords: ["settings", ...SETTINGS_KEYWORDS[section]],
    run: () => {
      context.closeNowPlaying();
      openSettings(section);
    },
  })),
  {
    id: "go.whatsNew",
    group: "go",
    label: () => a().whatsNew,
    keywords: ["news", "update", "version", "nouveautés", "mise à jour"],
    available: () => whatsNew.latest.length > 0,
    run: () => {
      context.closeNowPlaying();
      openWhatsNew();
    },
  },
  {
    id: "go.nowPlaying",
    group: "go",
    label: () => a().nowPlaying,
    keywords: ["now", "playing", "lyrics", "paroles"],
    available: hasTrack,
    run: () => context.openNowPlaying(),
  },
  {
    id: "go.queue",
    group: "go",
    label: () => a().queue,
    keywords: ["queue", "file"],
    available: () => session() && desktop(),
    run: () => context.toggleQueue(),
  },
  {
    id: "go.blindTest",
    group: "go",
    label: () => t.blindTest.inProgress,
    keywords: ["blind", "test", "quiz", "jeu", "game"],
    available: () => session() && player.state.blindTest,
    run: () => open({ name: "blindTest" }),
  },
  {
    id: "go.back",
    group: "go",
    label: () => a().back,
    keywords: ["back", "retour"],
    shortcut: () => shortcutLabel("back"),
    available: canGoBack,
    run: back,
  },
  {
    id: "go.forward",
    group: "go",
    label: () => a().forward,
    keywords: ["forward", "next page", "suivant", "avancer"],
    shortcut: () => shortcutLabel("forward"),
    available: canGoForward,
    run: forward,
  },

  // Playback
  {
    id: "play.toggle",
    group: "playback",
    label: () => a().togglePause,
    keywords: ["play", "pause"],
    shortcut: () => t.palette.space,
    available: hasTrack,
    run: () => commands.togglePause(),
  },
  {
    id: "play.next",
    group: "playback",
    label: () => a().next,
    keywords: ["next", "skip"],
    available: () => session() && player.state.hasNext,
    run: () => commands.next(),
  },
  {
    id: "play.previous",
    group: "playback",
    label: () => a().previous,
    keywords: ["previous"],
    available: hasTrack,
    run: () => commands.previous(),
  },
  {
    id: "play.shuffle",
    group: "playback",
    label: () => (player.state.shuffle ? a().shuffleOff : a().shuffleOn),
    keywords: ["shuffle", "melanger"],
    available: session,
    run: () => commands.setShuffle(!player.state.shuffle),
  },
  {
    id: "play.shuffleSuggestions",
    group: "playback",
    label: () => (player.state.suggestions ? a().suggestionsOff : a().suggestionsOn),
    keywords: ["suggestions", "smart", "similar", "proches"],
    available: session,
    run: toggleSuggestions,
  },
  {
    id: "play.repeat",
    group: "playback",
    label: () => a().repeat(a().repeatModes[REPEAT_NEXT[player.state.repeat]]),
    keywords: ["repeat", "boucle", "loop"],
    available: session,
    run: () => commands.setRepeat(REPEAT_NEXT[player.state.repeat]),
  },
  {
    id: "play.like",
    group: "playback",
    label: () => (player.currentTrack && isLiked(player.currentTrack.id) ? a().unlike : a().like),
    keywords: ["like", "favori", "coeur", "heart"],
    available: hasTrack,
    run: () => player.currentTrack && toggleLike(player.currentTrack),
  },
  {
    id: "play.volumeUp",
    group: "playback",
    label: () => a().volumeUp,
    keywords: ["volume"],
    shortcut: () => shortcutLabel("volumeUp"),
    available: session,
    run: () => stepVolume(1),
  },
  {
    id: "play.volumeDown",
    group: "playback",
    label: () => a().volumeDown,
    keywords: ["volume"],
    shortcut: () => shortcutLabel("volumeDown"),
    available: session,
    run: () => stepVolume(-1),
  },
  {
    id: "play.mute",
    group: "playback",
    label: () => (player.state.volume.muted ? a().unmute : a().mute),
    keywords: ["mute", "volume", "son"],
    available: session,
    run: () => commands.setMuted(!player.state.volume.muted),
  },
  {
    id: "play.exclusive",
    group: "playback",
    label: () => a().exclusive,
    keywords: ["exclusive", "wasapi", "coreaudio", "bit-perfect"],
    available: () => session() && desktop() && exclusiveSupport !== "unavailable",
    run: toggleExclusive,
  },
  ...SLEEP_MINUTES.map((minutes): Action => ({
    id: `sleep.${minutes}`,
    group: "playback",
    label: () => a().sleepMinutes(minutes),
    keywords: ["sleep", "timer"],
    available: session,
    run: () => commands.setSleepTimer({ kind: "minutes", minutes }),
  })),
  {
    id: "sleep.endOfTrack",
    group: "playback",
    label: () => a().sleepEndOfTrack,
    keywords: ["sleep", "timer"],
    available: hasTrack,
    run: () => commands.setSleepTimer({ kind: "endOfTrack" }),
  },
  {
    id: "sleep.endOfContext",
    group: "playback",
    label: () => a().sleepEndOfContext[sleepScope()],
    keywords: ["sleep", "timer", "album", "playlist"],
    available: hasTrack,
    run: () => commands.setSleepTimer({ kind: "endOfContext" }),
  },
  {
    id: "sleep.cancel",
    group: "playback",
    label: () => a().sleepCancel,
    keywords: ["sleep", "timer"],
    available: () => session() && !!player.state.sleep,
    run: () => commands.setSleepTimer(null),
  },

  // Window
  {
    id: "window.mini",
    group: "window",
    label: () => a().miniPlayer,
    keywords: ["mini", "player"],
    shortcut: () => shortcutLabel("mini"),
    available: () => session() && desktop(),
    run: () => commands.openMiniPlayer(),
  },
  {
    id: "window.lyricsCaption",
    group: "window",
    label: () => (ui.settings.lyricsCaption ? a().lyricsCaptionOff : a().lyricsCaptionOn),
    keywords: ["lyrics", "paroles", "subtitles", "sous-titres"],
    available: () => session() && desktop(),
    run: () => setLyricsCaption(!ui.settings.lyricsCaption),
  },
  {
    id: "window.fullscreen",
    group: "window",
    label: () => a().fullscreen,
    keywords: ["fullscreen"],
    shortcut: () => shortcutLabel("fullscreen"),
    available: desktop,
    run: toggleFullscreen,
  },
  {
    id: "window.zoomIn",
    group: "window",
    label: () => a().zoomIn,
    keywords: ["zoom", "taille"],
    shortcut: () => shortcutLabel("zoomIn"),
    available: desktop,
    run: () => stepZoom(1),
  },
  {
    id: "window.zoomOut",
    group: "window",
    label: () => a().zoomOut,
    keywords: ["zoom", "taille"],
    shortcut: () => shortcutLabel("zoomOut"),
    available: desktop,
    run: () => stepZoom(-1),
  },
  {
    id: "window.zoomReset",
    group: "window",
    label: () => a().zoomReset,
    keywords: ["zoom", "taille"],
    shortcut: () => shortcutLabel("zoomReset"),
    available: desktop,
    run: () => stepZoom(0),
  },

  // Themes: one per entry, except the current theme.
  ...THEME_INFO.map((info): Action => ({
    id: `theme.${info.id}`,
    group: "theme",
    label: () => a().theme(themeName(info.id)),
    keywords: ["theme", info.id, info.scheme === "dark" ? "sombre dark" : "clair light"],
    available: () => ui.settings.theme !== info.id,
    run: () => setTheme(info.id),
  })),
];

const byId = new Map(ACTIONS.map((action) => [action.id, action]));

export function shortcutText(action: Action): string | null {
  const s = action.shortcut;
  return typeof s === "function" ? s() : (s ?? null);
}

const isOffered = (action: Action) => !action.available || action.available();

/** Actions offered now, in registry order. */
export function availableActions(): Action[] {
  return ACTIONS.filter(isOffered);
}

/** The action exists and can run now. */
export function actionOffered(id: string): boolean {
  const action = byId.get(id);
  return !!action && isOffered(action);
}

/** Runs an action; an error goes to a toast. No effect if it is not offered. */
export function runAction(id: string) {
  const action = byId.get(id);
  if (!action || !isOffered(action)) return;
  try {
    const result = action.run();
    if (result instanceof Promise)
      result.catch((e) => pushToast({ level: "error", message: String(e) }));
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}
