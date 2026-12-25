import { describe, expect, it } from "vitest";
import { cardKeys, filterCards, sortCards } from "./cardOrder";
import type { MediaItem } from "./ipc";

let nextId = 1;

function album(title: string, artist: string, releaseDate: string | null = null): MediaItem {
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
    albumType: "ALBUM",
    explicit: false,
    ai: false,
    hires: false,
  };
}

function playlist(title: string, numberOfTracks: number | null): MediaItem {
  return {
    kind: "playlist",
    uuid: `uuid-${nextId++}`,
    title,
    description: null,
    imageUrl: null,
    numberOfTracks,
    duration: null,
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

  it("does not modify the received list", () => {
    const before = titles(items);
    sortCards(items, { key: "title", descending: true });
    expect(titles(items)).toEqual(before);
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
