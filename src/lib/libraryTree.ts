// Library tree of the sidebar (#469): its rows, and the one that is the page shown.

import type { LibraryTree, PlaylistFolder, PlaylistSummary } from "./ipc";
import type { LibraryTab, Route } from "./stores/nav.svelte";

export const tabRow = (tab: LibraryTab) => `tab:${tab}`;
export const folderRow = (id: string) => `folder:${id}`;
export const playlistRow = (uuid: string) => `playlist:${uuid}`;

/** Row of the page shown, `null` if the tree has none on screen: closed, or its branch is. */
export function shownRow(
  route: Route,
  tree: LibraryTree,
  playlists: Pick<PlaylistSummary, "uuid">[] | null,
  folders: PlaylistFolder[] | null,
): string | null {
  if (!tree.open) return null;
  if (route.name === "library") return tabRow(route.tab);
  // The folders too wait for the playlists: until then the tree says that it loads, or that it failed.
  if (!tree.playlists || !playlists) return null;
  if (route.name === "folder") {
    return folders?.some((f) => f.id === route.id) ? folderRow(route.id) : null;
  }
  if (route.name !== "playlist" || !playlists.some((p) => p.uuid === route.uuid)) return null;
  const folder = folders?.find((f) => f.playlists.includes(route.uuid));
  return !folder || tree.folders.includes(folder.id) ? playlistRow(route.uuid) : null;
}

/** Open folders once `id` is opened or closed. Those deleted since, here or elsewhere, are
 *  forgotten, as soon as the folders are `known`. */
export function toggledFolders(
  open: string[],
  id: string,
  known: Pick<PlaylistFolder, "id">[] | null,
): string[] {
  const kept = open.filter((f) => f !== id && (!known || known.some((k) => k.id === f)));
  return open.includes(id) ? kept : [...kept, id];
}
