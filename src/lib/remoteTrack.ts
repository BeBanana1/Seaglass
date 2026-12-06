// Converts remote-control `GuestTrack` items into synthetic `Track` objects (#176).

import type { GuestTrack, Track } from "./ipc";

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
      coverLargeUrl: g.coverLarge ?? g.cover,
      color: null,
    },
    duration: g.duration,
    explicit: false,
    hires: false,
    ai: false,
    isrc: null,
  };
}
