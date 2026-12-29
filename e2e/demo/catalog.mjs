// Catalog of the demo app, in TIDAL's raw shapes (`src-tauri/src/tidal/raw.rs`). It is the invented
// one of the website demo (`src/lib/mock/demo.ts`), read through Vite, which that file needs for its
// covers: one catalog to maintain, the same in both demos. Vite is the app's own, from the
// `node_modules` of the repository's root: `pnpm install` there comes first, as for the app's build.
import { existsSync, readFileSync } from "node:fs";
import { basename, join } from "node:path";
import { createServer } from "vite";

const ROOT = join(import.meta.dirname, "..", "..");
const COVERS = join(ROOT, "src", "lib", "mock", "demo");

async function readDemo() {
  const vite = await createServer({
    root: ROOT,
    configFile: false,
    appType: "custom",
    logLevel: "error",
    // Apart from the app's own Vite server, which may run at the same time.
    cacheDir: join(ROOT, "node_modules", ".vite-demo-app"),
    optimizeDeps: { noDiscovery: true, include: [] },
    // The covers as files, never `data:`: their name is their id. Same as the website demo.
    build: { assetsInlineLimit: 0 },
    server: { middlewareMode: true, watch: null, hmr: false, ws: false },
  });
  try {
    return await vite.ssrLoadModule("/src/lib/mock/demo.ts");
  } finally {
    await vite.close();
  }
}

/** Image id of a cover file: `neon-harbor`, which the app asks as `images/neon/harbor/…`. */
function imageId(url) {
  if (!url) return null;
  const id = basename(url, ".svg");
  if (!cover(id)) throw new Error(`no cover file for ${url.slice(0, 80)}`);
  return id;
}

/** SVG file of an image id, or `null`. */
export function cover(id) {
  const file = join(COVERS, `${id}.svg`);
  return existsSync(file) ? readFileSync(file) : null;
}

const tags = (hires) => ({ tags: hires ? ["LOSSLESS", "HIRES_LOSSLESS"] : ["LOSSLESS"] });

const rawArtist = (a) => ({ id: a.id, name: a.name, picture: imageId(a.pictureUrl) });

const rawAlbum = ({ album, copyright }) => ({
  id: album.id,
  title: album.title,
  cover: imageId(album.coverUrl),
  vibrantColor: album.color,
  artists: album.artists,
  releaseDate: album.releaseDate,
  numberOfTracks: album.numberOfTracks,
  type: album.albumType,
  explicit: album.explicit,
  mediaMetadata: tags(album.hires),
  duration: album.duration,
  copyright,
});

const KEYS = ["C", "D", "Eb", "F", "G", "A", "Bb"];

const rawTrack = (t, i, copyright) => ({
  id: t.id,
  title: t.title,
  version: t.version,
  duration: t.duration,
  explicit: t.explicit,
  artists: t.artists,
  album: {
    id: t.album.id,
    title: t.album.title,
    cover: imageId(t.album.coverUrl),
    vibrantColor: t.album.color,
  },
  mediaMetadata: tags(t.hires),
  isrc: `XXDEM26${String(t.id % 100_000).padStart(5, "0")}`,
  streamReady: true,
  allowStreaming: true,
  trackNumber: i + 1,
  volumeNumber: 1,
  copyright,
  bpm: 72 + (t.id % 60),
  key: KEYS[t.id % KEYS.length],
  keyScale: t.id % 3 ? "MAJOR" : "MINOR",
});

const byId = (items) => new Map(items.map((item) => [item.id, item]));

export async function loadCatalog() {
  const { demoFixtures, searchDemo } = await readDemo();
  const fx = demoFixtures();
  const { pages } = fx;
  const albumTracks = new Map(
    pages.albums.map((p) => [p.album.id, p.tracks.map((t, i) => rawTrack(t, i, p.copyright))]),
  );
  const mixes = new Map(
    pages.mixes.map(({ mix, tracks }) => [
      mix.id,
      { ...mix, image: imageId(mix.imageUrl), tracks: tracks.map((t) => t.id) },
    ]),
  );
  return {
    artists: byId(pages.artists.map((p) => rawArtist(p.artist))),
    albums: byId(pages.albums.map(rawAlbum)),
    albumTracks,
    tracks: byId([...albumTracks.values()].flat()),
    topTracks: new Map(pages.artists.map((p) => [p.artist.id, p.topTracks.map((t) => t.id)])),
    mixes,
    /** As in the website demo: `{playlist, tracks}`, whose `library.mjs` keeps the state. */
    playlists: pages.playlists.map(({ playlist, tracks }) => ({
      ...playlist,
      image: imageId(playlist.imageUrl),
      tracks: tracks.map(({ id, addedAt }) => ({ id, addedAt })),
    })),
    home: fx.home,
    feed: fx.feed,
    library: fx.library,
    search: searchDemo,
  };
}
