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

/** Converts a `GuestTrack` from `RemoteView` into a synthetic `Track` for shared UI components.
 *  Artist/album IDs stay `0` because the remote API omits them: navigation/artist-blocking
 *  must check `id > 0`. */
export function guestToTrack(g: GuestTrack): Track {
  return {
    id: g.id,
    title: g.title,
    version: null,
    artists: g.artists ? [{ id: 0, name: g.artists }] : [],
    album: {
      id: 0,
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
