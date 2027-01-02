// "Save for later" (gitea#196), mirror of the ids held by the backend: used by the menus'
// "Save for later" / "Remove from Save for later" entries.

import type { LaterKind } from "../cardOrder";
import { commands, events, type LikedIds, type LikeTarget } from "../ipc";
import { refreshLibrary } from "./library.svelte";
import { pushToast, pushUndoToast } from "./toasts.svelte";
import { t } from "../i18n.svelte";

export const later = $state<{
  /** Read since the sign-in: before that, the empty sets mean nothing. */
  loaded: boolean;
  tracks: Set<number>;
  albums: Set<number>;
  artists: Set<number>;
  playlists: Set<string>;
  /** Writes in progress, by `kind:id` key. */
  pending: Set<string>;
  /** Cards shown in the tab (#369), kept until the sign-out or the end of the app: Back from an
   *  album finds the list as it was left. */
  kind: LaterKind;
}>({
  loaded: false,
  tracks: new Set(),
  albums: new Set(),
  artists: new Set(),
  playlists: new Set(),
  pending: new Set(),
  kind: "all",
});

/** Changes at each sign-out: what was asked before is the former account's (#349). */
let account = 0;

function apply(ids: LikedIds) {
  later.loaded = true;
  later.tracks = new Set(ids.tracks);
  later.albums = new Set(ids.albums);
  later.artists = new Set(ids.artists);
  later.playlists = new Set(ids.playlists);
}

function key(target: LikeTarget): string {
  return target.kind === "playlist" ? `playlist:${target.uuid}` : `${target.kind}:${target.id}`;
}

/** Write in progress for this item (dimmed button, gitea#227). */
export function isLaterPending(target: LikeTarget): boolean {
  return later.pending.has(key(target));
}

export function isSavedForLater(target: LikeTarget): boolean {
  switch (target.kind) {
    case "track":
      return later.tracks.has(target.id);
    case "album":
      return later.albums.has(target.id);
    case "artist":
      return later.artists.has(target.id);
    case "playlist":
      return later.playlists.has(target.uuid);
    case "mix":
      return false;
  }
}

export async function initLater() {
  await events.onLater(apply);
}

/** On sign-in. An error is not shown: only the menus depend on it, and the list is read
 * again when its tab opens. */
export async function loadLater() {
  const asked = account;
  try {
    const ids = await commands.laterIds();
    if (asked === account) apply(ids);
  } catch (e) {
    console.warn("Save for later list unreadable", e);
  }
}

export function clearLater() {
  account++;
  apply({ tracks: [], albums: [], artists: [], playlists: [], mixes: [] });
  later.loaded = false;
  later.kind = "all";
}

/** Writes in progress, by key: each one gives the state it leaves. */
const writes = new Map<string, Promise<boolean>>();

/**
 * Adds or removes; the state changes when the backend confirms (`later` event), then the
 * "Save for later" tab is read again. Nothing while a change of the same item is still being
 * sent.
 */
export async function toggleLater(target: LikeTarget) {
  if (target.kind === "mix") return;
  if (!writes.has(key(target))) await setLater(target, !isSavedForLater(target));
}

function setLater(target: LikeTarget, saved: boolean): Promise<boolean> {
  const k = key(target);
  const write = sendLater(target, k, saved).finally(() => writes.delete(k));
  writes.set(k, write);
  return write;
}

async function sendLater(target: LikeTarget, k: string, saved: boolean): Promise<boolean> {
  const asked = account;
  later.pending = new Set(later.pending).add(k);
  try {
    await commands.setSavedForLater(target, saved);
    // Signed out meanwhile (#540), like the favorites.
    if (asked !== account) return saved;
    if (saved) pushToast({ level: "info", message: t.library.later.saved });
    else pushUndoToast(t.library.later.removed, () => void restoreLater(target, asked));
    refreshLibrary("later");
    return saved;
  } catch (e) {
    if (asked === account) pushToast({ level: "error", message: String(e) });
    return !saved;
  } finally {
    const pending = new Set(later.pending);
    pending.delete(k);
    later.pending = pending;
  }
}

/** "Undo" of a removal: puts the item back unless it already is (#426), like the favorites. */
async function restoreLater(target: LikeTarget, asked: number) {
  const k = key(target);
  let saved = isSavedForLater(target);
  for (let write = writes.get(k); write; write = writes.get(k)) saved = await write;
  if (!saved && asked === account) await setLater(target, true);
}
