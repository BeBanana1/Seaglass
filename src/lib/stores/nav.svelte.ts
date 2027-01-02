// Internal navigation: a stack of routes, with no URL (the app has a single window), and
// the pages left by going back, to go forward again (#222), as in a browser.

import type { RadioSeed, SmartList } from "../ipc";

/** Library tabs, in the order of the page and of the sidebar's tree (#469). */
export const LIBRARY_TABS = ["playlists", "mixes", "albums", "artists", "tracks", "later"] as const;
export type LibraryTab = (typeof LIBRARY_TABS)[number];

/** Settings tabs, in the order of the page. */
export const SETTINGS_SECTIONS = [
  "themes",
  "display",
  "playback",
  "connections",
  "system",
  "data",
  "about",
] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];

export type Route =
  | { name: "home" }
  | { name: "feed" }
  | { name: "search" }
  | { name: "library"; tab: LibraryTab }
  /** Local listening statistics (gitea#326), opened from the library. */
  | { name: "stats" }
  /** Recap of the month and the year (gitea#417), opened from the statistics. */
  | { name: "recap" }
  /** Local smart playlist (gitea#383). */
  | { name: "smart"; list: SmartList }
  /** Custom smart playlist (#153). */
  | { name: "customSmart"; id: string }
  | { name: "settings"; section: SettingsSection }
  /** `track`: highlighted track (pasted link, gitea#203). */
  | { name: "album"; id: number; track?: number }
  | { name: "artist"; id: number }
  /** Tracks where a person is credited (gitea#429), opened from the credits. */
  | { name: "contributor"; id: number }
  | { name: "playlist"; uuid: string }
  /** Playlist folder of the library (gitea#331). */
  | { name: "folder"; id: string }
  | { name: "mix"; id: string }
  /** Playlist from another service, to import (gitea#328). */
  | { name: "import"; link: string }
  | { name: "radio"; seed: RadioSeed; id: number }
  /** Blind test (gitea#434): setup, game in progress or score. */
  | { name: "blindTest" };

const MAX_HISTORY = 50;

export const nav = $state<{ stack: Route[]; forward: Route[] }>({
  stack: [{ name: "home" }],
  forward: [],
});

export function current(): Route {
  return nav.stack[nav.stack.length - 1];
}

/** On sign-out: the pages visited belong to the account that leaves (#349). */
export function resetNav() {
  nav.stack = [{ name: "home" }];
  nav.forward = [];
}

/** Opens a new page: the pages to go forward to are forgotten, as in a browser. */
export function go(route: Route) {
  nav.stack = [...nav.stack, route].slice(-MAX_HISTORY);
  nav.forward = [];
}

/** Replaces the current page (tab change, menu entry); the pages ahead are kept. */
export function replace(route: Route) {
  nav.stack = [...nav.stack.slice(0, -1), route];
}

/** Opens a settings section: switches section if the page is already open. */
export function openSettings(section: SettingsSection = "themes") {
  const route: Route = { name: "settings", section };
  if (current().name === "settings") replace(route);
  else go(route);
}

export function back() {
  if (nav.stack.length <= 1) return;
  nav.forward = [...nav.forward, current()].slice(-MAX_HISTORY);
  nav.stack = nav.stack.slice(0, -1);
}

export function canGoBack(): boolean {
  return nav.stack.length > 1;
}

/** Leaves the page of a list that was just deleted. Opened from the sidebar in place of the first
 *  page, it has none to go back to: the library, rather than a page about nothing (#469). Not
 *  `back()`, after which Forward would lead to it. */
export function leaveDeleted() {
  if (canGoBack()) nav.stack = nav.stack.slice(0, -1);
  else replace({ name: "library", tab: "playlists" });
}

/** Goes back to the page left by the last `back()`. */
export function forward() {
  const route = nav.forward[nav.forward.length - 1];
  if (!route) return;
  nav.forward = nav.forward.slice(0, -1);
  nav.stack = [...nav.stack, route].slice(-MAX_HISTORY);
}

export function canGoForward(): boolean {
  return nav.forward.length > 0;
}
