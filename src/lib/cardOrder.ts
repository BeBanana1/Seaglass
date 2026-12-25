// Filter and sort of the library's cards (albums, artists, playlists), as `trackOrder.ts` does for
// tracks. Presentation only: no request, the list received from the backend is not modified.

import { mediaTitle } from "./format";
import type { MediaItem } from "./ipc";
import { collate, matcher, normalize, type SortKey, type TrackSort } from "./trackOrder";

/** Library tabs made of cards that can be filtered and sorted. */
export type CardTab = "albums" | "artists" | "playlists";

interface CardList {
  /** Name under which the backend remembers the sort. */
  list: string;
  /** Offered criteria, in the menu order. */
  keys: SortKey[];
  /** Order the service gives. It has no date for a playlist, and puts the followed ones last. */
  sort: TrackSort;
}

const NEWEST: TrackSort = { key: "added", descending: true };

export const CARD_LISTS: Record<CardTab, CardList> = {
  albums: { list: "libraryAlbums", keys: ["added", "title", "artist", "year"], sort: NEWEST },
  artists: { list: "libraryArtists", keys: ["added", "title"], sort: NEWEST },
  playlists: {
    list: "libraryPlaylists",
    keys: ["position", "title", "tracks"],
    sort: { key: "position", descending: false },
  },
};

const artists = (item: MediaItem) =>
  item.kind === "album" ? item.artists.map((a) => a.name).join(", ") : "";

// Search text of each card, computed once per object.
const haystacks = new WeakMap<MediaItem, string>();

function haystack(item: MediaItem): string {
  let text = haystacks.get(item);
  if (text === undefined) {
    text = normalize(`${mediaTitle(item)} ${artists(item)}`);
    haystacks.set(item, text);
  }
  return text;
}

/** Keeps the cards whose title or artists contain every word. */
export function filterCards(items: MediaItem[], query: string): MediaItem[] {
  const matches = matcher(query);
  return matches ? items.filter((item) => matches(haystack(item))) : items;
}

/** Value compared for a sort by number or date; `null`: unknown. */
function rank(item: MediaItem, key: "year" | "tracks"): string | number | null {
  if (key === "year") return item.kind === "album" ? item.releaseDate : null;
  return item.kind === "album" || item.kind === "playlist" ? item.numberOfTracks : null;
}

/** Stable sort; on a tie, the received order. Cards without the value stay at the end. */
export function sortCards(items: MediaItem[], sort: TrackSort): MediaItem[] {
  const { key, descending } = sort;
  const dir = descending ? -1 : 1;
  switch (key) {
    // The received order is the newest first: the cards carry no date.
    case "added":
      return descending ? items : [...items].reverse();
    case "title":
      return [...items].sort((a, b) => dir * collate(mediaTitle(a), mediaTitle(b)));
    case "artist":
      return [...items].sort((a, b) => dir * collate(artists(a), artists(b)));
    case "year":
    case "tracks":
      return [...items].sort((a, b) => {
        const [x, y] = [rank(a, key), rank(b, key)];
        if (x === null || y === null) return x === y ? 0 : x === null ? 1 : -1;
        return x === y ? 0 : dir * (x < y ? -1 : 1);
      });
    default:
      return descending ? [...items].reverse() : items;
  }
}

/** Key of each card: what it shows and its occurrence, as a row can hold the same item twice.
 *  A sorted or filtered list then moves its cards instead of loading other covers into them. */
export function cardKeys(items: MediaItem[]): string[] {
  const seen = new Map<string, number>();
  return items.map((item) => {
    const id = `${item.kind}-${item.kind === "playlist" ? item.uuid : item.id}`;
    const n = seen.get(id) ?? 0;
    seen.set(id, n + 1);
    return n === 0 ? id : `${id}-${n}`;
  });
}
