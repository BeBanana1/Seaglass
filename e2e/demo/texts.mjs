// Invented texts of the demo app: lyrics, credits and biographies.

const VERSES = [
  [
    "Glass worn smooth by the tide",
    "keeps the colour of summers gone by",
    "I carry it home in my hand",
  ],
  ["", "And the waves come back", "and the light remembers", "all the things we never said"],
  [
    "A bottle thrown a hundred years ago",
    "",
    "returns in slow green pieces",
    "softer than it left",
  ],
  ["", "And the waves come back", "and the light remembers", "all the things we never said"],
];

/** `[mm:ss.cc]`, rounded first: 59.996 s is `[01:00.00]`, not `[00:60.00]`. */
const stamp = (seconds) => {
  const total = Math.round(seconds * 100);
  const two = (n) => String(n).padStart(2, "0");
  return `[${two(Math.floor(total / 6000))}:${two(Math.floor(total / 100) % 60)}.${two(total % 100)}]`;
};

/** One track in five has none, one in five has them without timing; `null`: none. */
export function lyrics(track) {
  if (track.id % 5 === 0) return null;
  const lines = VERSES.flat();
  const step = (track.duration - 12) / lines.length;
  return {
    trackId: track.id,
    lyricsProvider: "Seaglass demo",
    isRightToLeft: false,
    lyrics: lines.join("\n"),
    subtitles:
      track.id % 5 === 1
        ? null
        : lines.map((text, i) => `${stamp(6 + i * step)} ${text}`.trimEnd()).join("\n"),
  };
}

/** The artist after this one in the catalog, the first one after the last. */
export const nextArtist = (artist, artists) => {
  const all = [...artists.values()];
  return all[(all.findIndex((a) => a.id === artist.id) + 1) % all.length];
};

/** The next artist produces: an artist's page of credits lists tracks of others too. */
export function credits(track, artists) {
  const [artist] = track.artists;
  const producer = nextArtist(artist, artists);
  const person = ({ id, name }) => ({ id, name });
  return [
    { type: "Composer", contributors: [person(artist)] },
    { type: "Lyricist", contributors: [person(artist)] },
    { type: "Producer", contributors: [person(producer)] },
    { type: "Mastering Engineer", contributors: [{ name: "Invented Engineer" }] },
  ];
}

export function biography(artist, albums, artists) {
  const [album] = albums;
  const producer = nextArtist(artist, artists);
  return {
    source: "Seaglass demo",
    text:
      `${artist.name} is an invented artist of the Seaglass demo, first heard on ` +
      `[wimpLink albumId="${album.id}"]${album.title}[/wimpLink].<br/><br/>` +
      `Often produced by [wimpLink artistId="${producer.id}"]${producer.name}[/wimpLink].`,
  };
}
