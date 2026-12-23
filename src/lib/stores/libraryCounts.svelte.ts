// Number of items of each library tab, shown before the tab is opened (#328).

import { commands, type LibraryCounts, type TabCount } from "../ipc";
import { later } from "./later.svelte";
import { library } from "./library.svelte";
import { likes } from "./likes.svelte";
import type { LibraryTab } from "./nav.svelte";

/** Sizes of the lists kept on disk since their last full read. */
let saved = $state.raw<LibraryCounts | null>(null);
let request = 0;

export async function loadLibraryCounts() {
  const asked = ++request;
  try {
    const counts = await commands.libraryCounts();
    // Signed out meanwhile: these are the former account's.
    if (asked === request) saved = counts;
  } catch (e) {
    console.warn("library counts", e);
  }
}

export function clearLibraryCounts() {
  request++;
  saved = null;
}

/** The tab's own list if it was opened, otherwise the ids loaded at sign-in, otherwise the size of
 *  the copy on disk. `null`: not known yet, never shown as 0. */
export function tabCount(tab: LibraryTab): TabCount | null {
  const { items, truncated } = library[tab];
  if (items) return { count: items.length, truncated };
  const ids = idCount(tab);
  if (ids !== null) return { count: ids, truncated: false };
  return tab === "mixes" || tab === "later" ? null : (saved?.[tab] ?? null);
}

/** Only where the ids match the list: those of the tracks also count unavailable ones, those of
 *  the playlists miss the account's own. */
function idCount(tab: LibraryTab): number | null {
  switch (tab) {
    case "albums":
    case "artists":
    case "mixes":
      return likes.loaded ? likes[tab].size : null;
    case "later":
      return later.loaded
        ? later.tracks.size + later.albums.size + later.artists.size + later.playlists.size
        : null;
    default:
      return null;
  }
}
