// Converts remote-control `GuestTrack` items into synthetic `Track` objects (#176).

import type { GuestTrack, Track } from "./ipc";

/** Upgrades a 160x160 TIDAL cover URL (used by `GuestTrack`) to 640x640 for "Now playing". */
export function largeCoverUrl(url: string | null): string | null {
  if (!url) return null;
  if (url.startsWith("https://resources.tidal.com/") && url.endsWith("/160x160.jpg")) {
    return `${url.slice(0, -"/160x160.jpg".length)}/640x640.jpg`;
  }
  return url;
}

/** Converts a `GuestTrack` from `RemoteView` into a `Track` for shared UI components.
 *  Falls back to `id: 0` placeholders when talking to an older server without `albumId` /
 *  `artistRefs`: navigation and artist-blocking check `id > 0`. */
export function guestToTrack(g: GuestTrack): Track {
  return {
    id: g.id,
    title: g.title,
    version: null,
    artists: g.artistRefs?.length ? g.artistRefs : g.artists ? [{ id: 0, name: g.artists }] : [],
    album: {
      id: g.albumId ?? 0,
      title: g.album,
      coverUrl: g.cover,
      coverSmallUrl: g.cover,
      coverLargeUrl: largeCoverUrl(g.cover),
      color: null,
    },
    duration: g.duration,
    explicit: false,
    hires: false,
    ai: false,
    isrc: null,
  };
}
