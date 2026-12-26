import { describe, expect, it } from "vitest";
import {
  CARD_LISTS,
  cardDurations,
  cardKeys,
  filterCards,
  laterKeys,
  laterKind,
  sortCards,
} from "./cardOrder";
import type { MediaItem } from "./ipc";

let nextId = 1;

function album(
  title: string,
  artist: string,
  releaseDate: string | null = null,
  duration: number | null = null,
): MediaItem {
  return {
    kind: "album",
    id: nextId++,
    title,
    artists: [{ id: 1, name: artist }],
    coverUrl: null,
    coverLargeUrl: null,
    color: null,
    releaseDate,
    numberOfTracks: null,
    duration,
    albumType: "ALBUM",
    explicit: false,
    ai: false,
    hires: false,
  };
}

function playlist(
  title: string,
  numberOfTracks: number | null,
  duration: number | null = null,
): MediaItem {
  return {
    kind: "playlist",
    uuid: `uuid-${nextId++}`,
    title,
    description: null,
    imageUrl: null,
    numberOfTracks,
    duration,
    editorial: false,
    mine: true,
  };
}

const titles = (items: MediaItem[]) => items.map((i) => (i.kind === "artist" ? i.name : i.title));

describe("filterCards", () => {
  const items = [album("Homework", "Daft Punk"), album("Moon Safari", "Air"), album("Été", "Zoé")];

  it("matches every word in the title or the artist, without accents", () => {
    expect(titles(filterCards(items, "punk home"))).toEqual(["Homework"]);
    expect(titles(filterCards(items, "ete ZOE"))).toEqual(["Été"]);
    expect(filterCards(items, "safari punk")).toEqual([]);
  });

  it("an empty query keeps the same list", () => {
    expect(filterCards(items, "  ")).toBe(items);
  });
});

describe("sortCards", () => {
  const items = [
    album("Zebra", "Björk", "2001-05-01"),
    album("apple", "Air", null),
    album("Éclat", "bjork", "1998-01-16"),
  ];

  it("date added: the received order, or its reverse", () => {
    expect(sortCards(items, { key: "added", descending: true })).toBe(items);
    expect(titles(sortCards(items, { key: "added", descending: false }))).toEqual([
      "Éclat",
      "apple",
      "Zebra",
    ]);
  });

  it("title and artist: without case or accents, ties in the received order", () => {
    expect(titles(sortCards(items, { key: "title", descending: false }))).toEqual([
      "apple",
      "Éclat",
      "Zebra",
    ]);
    expect(titles(sortCards(items, { key: "artist", descending: false }))).toEqual([
      "apple",
      "Zebra",
      "Éclat",
    ]);
  });

  it("year: an unknown date stays at the end in both directions", () => {
    const sort = (descending: boolean) => titles(sortCards(items, { key: "year", descending }));
    expect(sort(true)).toEqual(["Zebra", "Éclat", "apple"]);
    expect(sort(false)).toEqual(["Éclat", "Zebra", "apple"]);
  });

  it("playlists: number of tracks, and the service's order", () => {
    const lists = [playlist("A", 3), playlist("B", null), playlist("C", 120)];
    expect(titles(sortCards(lists, { key: "tracks", descending: true }))).toEqual(["C", "A", "B"]);
    expect(sortCards(lists, { key: "position", descending: false })).toBe(lists);
  });

  it("duration: albums and playlists together, an unknown one at the end in both directions", () => {
    // Copied to the disk by an earlier version: the field is not there at all.
    const old = album("Old copy", "X");
    delete (old as { duration?: number | null }).duration;
    const list = [
      old,
      playlist("Empty", 0, 0),
      album("Long", "X", null, 5400),
      playlist("Endless", 300, 68_000),
      album("Unknown", "X"),
      album("Single", "X", null, 200),
    ];
    const unknown = ["Old copy", "Empty", "Unknown"];
    const sort = (descending: boolean) => sortCards(list, { key: "duration", descending });
    expect(titles(sort(false))).toEqual(["Single", "Long", "Endless", ...unknown]);
    expect(titles(sort(true))).toEqual(["Endless", "Long", "Single", ...unknown]);
    const shown = cardDurations(sort(false));
    expect(shown.slice(3)).toEqual(["", "", ""]);
    expect(shown.slice(0, 3).every((text) => text !== "")).toBe(true);
  });

  it("does not modify the received list", () => {
    const before = titles(items);
    sortCards(items, { key: "title", descending: true });
    expect(titles(items)).toEqual(before);
  });
});

describe("Save for later", () => {
  const [a, p] = [album("A", "X"), playlist("P", 1)];

  it("shows the wanted kind, or the only one there is", () => {
    expect(laterKind([a, p], "all")).toBe("all");
    expect(laterKind([a, p], "playlist")).toBe("playlist");
    // The last playlist was removed while only the playlists were shown.
    expect(laterKind([a], "playlist")).toBe("album");
    expect(laterKind([p], "album")).toBe("playlist");
  });

  it("offers the artist and the year for albums only", () => {
    expect(laterKeys("album")).toEqual(CARD_LISTS.albums.keys);
    for (const kind of ["all", "playlist"] as const)
      expect(laterKeys(kind)).toEqual(["added", "title", "duration"]);
  });
});

describe("cardKeys", () => {
  it("one key per card, even for the same item twice", () => {
    const a = album("A", "X");
    const keys = cardKeys([a, playlist("P", 1), a]);
    expect(new Set(keys).size).toBe(3);
    expect(keys[2]).toBe(`${keys[0]}-1`);
  });
});
