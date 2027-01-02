// Fake TIDAL server of the end-to-end tests (#111). The `e2e` build sends every TIDAL request
// here as `http://127.0.0.1:<port>/<host>/<path>` (`src-tauri/src/tidal/e2e.rs`). Answers come
// from `fixtures/`, an invented catalog written in TIDAL's raw shapes. Any route not listed
// answers 404 and is recorded: the suite fails on it, so a backend calling a new endpoint is
// noticed. Bodies are never logged.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import {
  json,
  playLogRoute,
  missing,
  OPEN,
  printUnknown,
  route,
  serve,
  tokenRoute,
  V1,
  V2,
} from "./http.mjs";

const FIXTURES = join(import.meta.dirname, "fixtures");
const fixture = (name) => JSON.parse(readFileSync(join(FIXTURES, `${name}.json`), "utf8"));

const page = (items) => ({ items, totalNumberOfItems: items.length, offset: 0, limit: 100 });

const tracks = fixture("tracks");
const album = fixture("album");
const findTrack = (id) => tracks.find((t) => t.id === Number(id));

/** `[method, pattern, handler(match, url, body)]`, first match wins. */
const ROUTES = [
  tokenRoute(fixture("session")),
  ["GET", route(V1, "sessions"), () => json(fixture("session"))],
  // Library: empty, read at startup.
  ["GET", route(V1, "users/\\d+/favorites/ids"), () => json(fixture("favorite-ids"))],
  [
    "GET",
    route(V1, "users/\\d+/favorites/(tracks|albums|artists|playlists)"),
    () => json(page([])),
  ],
  ["GET", route(V2, "favorites/mixes/ids"), () => json({ content: [], cursor: null })],
  [
    "GET",
    route(V2, "feed/activities"),
    () => json({ activities: [], stats: { totalNotSeenActivities: 0 } }),
  ],
  [
    "GET",
    route(OPEN, "userCollectionSaveForLaters/me/relationships/items"),
    () => json({ data: [], links: {} }),
  ],
  // Catalog.
  ["GET", route(V2, "home/feed/static"), () => json(fixture("home"))],
  ["GET", route(V1, "search"), () => json(fixture("search"))],
  ["GET", route(V1, "albums/(\\d+)"), (m) => (+m[1] === album.id ? json(album) : missing())],
  ["GET", route(V1, "albums/(\\d+)/tracks"), (m) => json(page(+m[1] === album.id ? tracks : []))],
  // Hi-res edition lookup by ISRC (`tidal/hires.rs`): only the track itself.
  [
    "GET",
    route(V1, "tracks"),
    (_m, url) => json(page(tracks.filter((t) => t.isrc === url.searchParams.get("isrc")))),
  ],
  ["GET", route(V1, "artists/(\\d+)/albums"), (m) => json(page(+m[1] === 9001 ? [album] : []))],
  ["GET", route(V1, "tracks/(\\d+)"), (m) => (findTrack(m[1]) ? json(findTrack(m[1])) : missing())],
  [
    "GET",
    route(V1, "tracks/(\\d+)/playbackinfopostpaywall"),
    (m) => (findTrack(m[1]) ? json({ ...fixture("playback"), trackId: Number(m[1]) }) : missing()),
  ],
  // Automatic radio: none for any track.
  ["GET", route(V1, "tracks/(\\d+)/radio"), missing],
  playLogRoute,
];

export const startServer = () => serve(ROUTES);

// `node server.mjs`: run alone, to try the e2e build by hand.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const server = await startServer();
  console.log(`SEAGLASS_E2E_SERVER=${server.url}`);
  printUnknown(server);
}
