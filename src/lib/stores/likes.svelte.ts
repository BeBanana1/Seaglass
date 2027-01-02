// Favorites (gitea#4, gitea#81, gitea#204), mirror of the sets held by the backend: hearts of tracks,
// albums, playlists and mixes, "Follow" button of artists.

import { commands, events, type LikedIds, type LikeTarget, type Track, type TrackId } from "../ipc";
import { refreshLibrary } from "./library.svelte";
import { pushToast, pushUndoToast } from "./toasts.svelte";
import { t } from "../i18n.svelte";

export const likes = $state<{
  /** Read since the sign-in: before that, the empty sets mean nothing. */
  loaded: boolean;
  tracks: Set<TrackId>;
  albums: Set<number>;
  artists: Set<number>;
  playlists: Set<string>;
  mixes: Set<string>;
  /** Writes in progress, by `targetKey`. */
  pending: Set<string>;
}>({
  loaded: false,
  tracks: new Set(),
  albums: new Set(),
  artists: new Set(),
  playlists: new Set(),
  mixes: new Set(),
  pending: new Set(),
});

/** Changes at each sign-out: what was asked before is the former account's (#349). */
let account = 0;

function apply(ids: LikedIds) {
  likes.loaded = true;
  likes.tracks = new Set(ids.tracks);
  likes.albums = new Set(ids.albums);
  likes.artists = new Set(ids.artists);
  likes.playlists = new Set(ids.playlists);
  likes.mixes = new Set(ids.mixes);
}

export function targetKey(target: LikeTarget): string {
  return target.kind === "playlist" ? `playlist:${target.uuid}` : `${target.kind}:${target.id}`;
}

export function isFavorite(target: LikeTarget): boolean {
  switch (target.kind) {
    case "track":
      return likes.tracks.has(target.id);
    case "album":
      return likes.albums.has(target.id);
    case "artist":
      return likes.artists.has(target.id);
    case "playlist":
      return likes.playlists.has(target.uuid);
    case "mix":
      return likes.mixes.has(target.id);
  }
}

export function isLiked(id: TrackId): boolean {
  return likes.tracks.has(id);
}

export function isPending(target: LikeTarget): boolean {
  return likes.pending.has(targetKey(target));
}

export async function initLikes() {
  await events.onLikes(apply);
}

/** On sign-in: first load (one request, the whole library). */
export async function loadLikes() {
  const asked = account;
  try {
    const ids = await commands.likes();
    if (asked === account) apply(ids);
  } catch (e) {
    if (asked !== account) return;
    pushToast({ level: "error", message: t.common.likesError(String(e)) });
  }
}

export function clearLikes() {
  account++;
  apply({ tracks: [], albums: [], artists: [], playlists: [], mixes: [] });
  likes.loaded = false;
}

/** Library tab that lists this kind of favorite. */
const TABS = { album: "albums", artist: "artists", playlist: "playlists", mix: "mixes" } as const;

/** Writes in progress, by `targetKey`: each one gives the state it leaves. */
const writes = new Map<string, Promise<boolean>>();

/**
 * Adds to or removes from favorites; the state changes when the backend confirms (`likes`
 * event), then the matching library tab is read again. Nothing while a change of the same item
 * is still being sent.
 */
export async function toggleFavorite(target: LikeTarget) {
  if (!writes.has(targetKey(target))) await setFavorite(target, !isFavorite(target));
}

function setFavorite(target: LikeTarget, liked: boolean): Promise<boolean> {
  const key = targetKey(target);
  const write = sendFavorite(target, key, liked).finally(() => writes.delete(key));
  writes.set(key, write);
  return write;
}

async function sendFavorite(target: LikeTarget, key: string, liked: boolean): Promise<boolean> {
  const asked = account;
  likes.pending = new Set(likes.pending).add(key);
  try {
    await commands.setLiked(target, liked);
    // Signed out meanwhile (#540): nothing to say or to read again for another account.
    if (asked !== account) return liked;
    // Removal (gitea#349): undoable in one click; the restored favorite gets a new date.
    if (!liked) pushUndoToast(t.common.unliked, () => void restoreFavorite(target, asked));
    if (target.kind !== "track") refreshLibrary(TABS[target.kind]);
    return liked;
  } catch (e) {
    if (asked === account) pushToast({ level: "error", message: String(e) });
    return !liked;
  } finally {
    const pending = new Set(likes.pending);
    pending.delete(key);
    likes.pending = pending;
  }
}

/** "Undo" of a removal: puts the favorite back unless something else already did, a click on the
 *  heart for example (#426). `asked`: the account it was removed from. */
async function restoreFavorite(target: LikeTarget, asked: number) {
  const key = targetKey(target);
  let liked = isFavorite(target);
  // The change still being sent decides: its answer says where things stand.
  for (let write = writes.get(key); write; write = writes.get(key)) liked = await write;
  if (!liked && asked === account) await setFavorite(target, true);
}

export function toggleLike(track: Track) {
  return toggleFavorite({ kind: "track", id: track.id });
}
