// Playlist folders (gitea#331): read with the Playlists tab, kept up to date after each write
// the backend confirms. With no folder, `items` is empty and nothing is shown.

import { commands, type PlaylistFolder, type PlaylistSummary } from "../ipc";
import { t } from "../i18n.svelte";
import { pushToast, pushUndoToast } from "./toasts.svelte";

export const folders = $state<{ items: PlaylistFolder[] | null; loading: boolean }>({
  items: null,
  loading: false,
});

/** Changes at each sign-out: what was asked before is the former account's (#349). */
let account = 0;

/** Changes at each write that TIDAL received: a read under way may be older, and starts again. */
let writes = 0;

let reading: Promise<void> = Promise.resolve();

/** Loads the folders if they are not loaded yet (`force` to read them again), or waits for the read
 * under way. An error leaves the list as it is: the playlists stay shown flat, with no message. */
export function loadFolders(force = false): Promise<void> {
  if (folders.loading) return reading;
  if (folders.items && !force) return Promise.resolve();
  return (reading = read());
}

async function read() {
  const asked = account;
  folders.loading = true;
  try {
    let items: PlaylistFolder[];
    let seen: number;
    do {
      seen = writes;
      items = await commands.playlistFolders();
    } while (asked === account && seen !== writes);
    if (asked === account) folders.items = items;
  } catch (e) {
    console.warn("playlist folders unreadable", e);
  } finally {
    // The next account may be reading its own.
    if (asked === account) folders.loading = false;
  }
}

export function clearFolders() {
  account++;
  folders.items = null;
  folders.loading = false;
}

/** Folder that holds this playlist, if any. */
export function folderOf(uuid: string): PlaylistFolder | undefined {
  return folders.items?.find((f) => f.playlists.includes(uuid));
}

export function folderById(id: string): PlaylistFolder | undefined {
  return folders.items?.find((f) => f.id === id);
}

/** Playlists of a folder, in the library's order; those no longer in it (deleted, no
 * longer followed) drop out on their own. */
export function folderPlaylists<T extends Pick<PlaylistSummary, "uuid">>(
  folder: PlaylistFolder,
  all: T[],
): T[] {
  const inside = new Set(folder.playlists);
  return all.filter((p) => inside.has(p.uuid));
}

/** Playlists outside any folder. */
export function rootPlaylists<T extends Pick<PlaylistSummary, "uuid">>(all: T[]): T[] {
  const filed = new Set((folders.items ?? []).flatMap((f) => f.playlists));
  return filed.size === 0 ? all : all.filter((p) => !filed.has(p.uuid));
}

function sortByName(items: PlaylistFolder[]): PlaylistFolder[] {
  return [...items].sort((a, b) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: "base" }),
  );
}

function error(e: unknown) {
  pushToast({ level: "error", message: String(e) });
}

/** Playlists by the folder they are in now (`null`: none), to put them back there. */
function places(uuids: string[]): Map<string | null, string[]> {
  const places = new Map<string | null, string[]>();
  for (const uuid of uuids) {
    const id = folderOf(uuid)?.id ?? null;
    places.set(id, [...(places.get(id) ?? []), uuid]);
  }
  return places;
}

/** Moves playlists into an existing folder, or out of their folder (`folderId` null). The message
 *  offers to undo the move (#469), except for the one that undoes it. */
export async function movePlaylists(
  uuids: string[],
  folderId: string | null,
  undoable = true,
): Promise<boolean> {
  const asked = account;
  const before = places(uuids);
  try {
    await commands.moveToFolder(uuids, folderId);
  } catch (e) {
    if (asked === account) error(e);
    return false;
  }
  if (asked !== account) return false;
  writes++;
  const moved = new Set(uuids);
  folders.items = (folders.items ?? []).map((f) => ({
    ...f,
    playlists: [...f.playlists.filter((u) => !moved.has(u)), ...(f.id === folderId ? uuids : [])],
  }));
  const target = folderId ? folderById(folderId) : undefined;
  const message = target ? t.library.folders.moved(target.name) : t.library.folders.movedOut;
  if (undoable) {
    pushUndoToast(message, async () => {
      for (const [id, list] of before) {
        if (asked === account) await movePlaylists(list, id, false);
      }
    });
  } else {
    pushToast({ level: "info", message });
  }
  return true;
}

/** Creates a folder with these playlists; returns the folder, or `null` on failure: read again
 * then, since the folder may exist with only some of them (#456). */
export async function createFolder(name: string, uuids: string[]): Promise<PlaylistFolder | null> {
  const asked = account;
  let created: PlaylistFolder;
  try {
    created = await commands.createFolder(name, uuids);
  } catch (e) {
    if (asked === account) {
      error(e);
      writes++;
      void loadFolders(true);
    }
    return null;
  }
  if (asked !== account) return null;
  writes++;
  pushToast({ level: "info", message: t.library.folders.created(created.name) });
  if (folders.items) {
    const moved = new Set(uuids);
    // A read that ended just before may already have it.
    const others = folders.items
      .filter((f) => f.id !== created.id)
      .map((f) => ({ ...f, playlists: f.playlists.filter((u) => !moved.has(u)) }));
    folders.items = sortByName([...others, created]);
  } else {
    // Not read yet: this one alone would pass for the whole list.
    await loadFolders(true);
    if (asked !== account) return null;
  }
  return created;
}

export async function renameFolder(id: string, name: string): Promise<boolean> {
  const asked = account;
  try {
    await commands.renameFolder(id, name);
  } catch (e) {
    if (asked === account) error(e);
    return false;
  }
  if (asked !== account) return false;
  writes++;
  const clean = name.trim();
  folders.items = sortByName(
    (folders.items ?? []).map((f) => (f.id === id ? { ...f, name: clean } : f)),
  );
  return true;
}

export async function deleteFolder(id: string): Promise<boolean> {
  const folder = folderById(id);
  const asked = account;
  try {
    await commands.deleteFolder(id);
  } catch (e) {
    if (asked === account) error(e);
    return false;
  }
  if (asked !== account) return false;
  writes++;
  folders.items = (folders.items ?? []).filter((f) => f.id !== id);
  if (folder) pushToast({ level: "info", message: t.library.folders.deleted(folder.name) });
  return true;
}

// "Move to folder…" dialog (components/FolderPicker.svelte).
export interface FolderPickerRequest {
  uuids: string[];
  /** What is being moved, for the header (the playlist's title). */
  label: string;
}

export const folderPicker = $state<{ request: FolderPickerRequest | null }>({ request: null });

export function openFolderPicker(request: FolderPickerRequest) {
  folderPicker.request = request;
  void loadFolders();
}

export function closeFolderPicker() {
  folderPicker.request = null;
}
