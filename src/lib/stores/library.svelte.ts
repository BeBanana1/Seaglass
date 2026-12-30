// Library loaded on demand, tab by tab, then kept in memory.

import {
  commands,
  type AlbumSummary,
  type ArtistSummary,
  type LaterItem,
  type LibraryList,
  type MixSummary,
  type PlaylistSummary,
  type TrackEntry,
} from "../ipc";
import type { LibraryTab } from "./nav.svelte";
import { pushToast } from "./toasts.svelte";

interface Slot<T> {
  items: T[] | null;
  /** List cut at the loading cap (gitea#91): only the most recent items are there. */
  truncated: boolean;
  /** Count announced by TIDAL, if known. */
  total: number | null;
  error: string | null;
  loading: boolean;
  /** The last read failed: `items` may be out of date, and is read again at the next visit. */
  stale: boolean;
  /** A refresh was asked during the read in progress, which may have started before the change
   *  that asks for it: one more read follows (#425). */
  again: boolean;
}

/** `items` is only ever replaced whole: `raw`, otherwise each field read on thousands of tracks goes
 *  through a proxy and creates a signal (#308). Never changed in place. */
class TabSlot<T> implements Slot<T> {
  items = $state.raw<T[] | null>(null);
  truncated = $state(false);
  total = $state<number | null>(null);
  error = $state<string | null>(null);
  loading = $state(false);
  stale = $state(false);
  again = false;
}

const empty = <T>(): Slot<T> => new TabSlot<T>();

export const library = $state({
  playlists: empty<PlaylistSummary>(),
  mixes: empty<MixSummary>(),
  albums: empty<AlbumSummary>(),
  artists: empty<ArtistSummary>(),
  tracks: empty<TrackEntry>(),
  later: empty<LaterItem>(),
});

/** Empties all library tabs when signing out or losing the session. */
export function clearLibrary() {
  library.playlists = empty<PlaylistSummary>();
  library.mixes = empty<MixSummary>();
  library.albums = empty<AlbumSummary>();
  library.artists = empty<ArtistSummary>();
  library.tracks = empty<TrackEntry>();
  library.later = empty<LaterItem>();
}

// Mixes come as a plain list (cursor, no cap); the rest as a `LibraryList`.
// `revision`: that of the copy shown. Only the liked tracks have one, and give `null` when they have
// not changed since (#309).
type Loader = (revision: string | null) => Promise<unknown[] | LibraryList<unknown> | null>;
const loaders: Record<LibraryTab, Loader> = {
  playlists: commands.libraryPlaylists,
  mixes: commands.libraryMixes,
  albums: commands.libraryAlbums,
  artists: commands.libraryArtists,
  tracks: commands.libraryTracks,
  later: commands.saveForLater,
};

/** Loads the tab if it is not loaded yet or if its last read failed (`force` to refresh).
 *
 * First load after launch (gitea#181): the copy saved during the previous run shows at once,
 * then the whole list is read again and replaces it, unless the copy has a revision and nothing
 * changed since (#309). An error on that read leaves the copy shown, with a toast unless `quiet`:
 * nobody asked for the read (#469). */
export async function loadLibrary(tab: LibraryTab, force = false, quiet = false) {
  const slot = library[tab];
  if (slot.loading) {
    slot.again ||= force;
    return;
  }
  if (slot.items && !slot.stale && !force) return;
  slot.loading = true;
  slot.error = null;
  let revision: string | null = null;
  try {
    // No copy on disk for mixes or for "Save for later".
    if (!slot.items && tab !== "mixes" && tab !== "later") {
      const cached = await commands.cachedLibrary(tab).catch(() => null);
      if (cached && !slot.items) {
        apply(slot, cached);
        // `force` reads the whole list, even when there was only a copy to show.
        if (!force) revision = cached.revision;
      }
    }
    const read = await loaders[tab](revision);
    if (read) apply(slot, read);
    slot.stale = false;
  } catch (e) {
    slot.stale = true;
    // Signed out meanwhile (`clearLibrary`): nobody waits for this list anymore.
    if (library[tab] !== slot) return;
    if (!slot.items) slot.error = String(e);
    else if (!quiet) pushToast({ level: "error", message: String(e) });
  } finally {
    slot.loading = false;
    const again = slot.again && library[tab] === slot;
    slot.again = false;
    if (again) void loadLibrary(tab, true);
  }
}

/** Reads the tab again after a change made in the app, if it was read or is being read. */
export function refreshLibrary(tab: LibraryTab) {
  if (library[tab].items || library[tab].loading) void loadLibrary(tab, true);
}

function apply(slot: Slot<unknown>, result: unknown[] | LibraryList<unknown>) {
  const list = Array.isArray(result) ? { items: result, truncated: false, total: null } : result;
  // Read again, often for nothing: the same array keeps the page as it is (#308).
  // Lengths first: a long list written as JSON takes megabytes.
  const same =
    slot.items?.length === list.items.length &&
    JSON.stringify(slot.items) === JSON.stringify(list.items);
  if (!same) slot.items = list.items;
  slot.truncated = list.truncated;
  slot.total = list.total;
}
