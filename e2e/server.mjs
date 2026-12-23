// Fake TIDAL server of the end-to-end tests (#111). The `e2e` build sends every TIDAL request
// here as `http://127.0.0.1:<port>/<host>/<path>` (`src-tauri/src/tidal/e2e.rs`). Answers come
// from `fixtures/`, an invented catalog written in TIDAL's raw shapes. Any route not listed
// answers 404 and is recorded: the suite fails on it, so a backend calling a new endpoint is
// noticed. Bodies are never logged.
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const FIXTURES = join(import.meta.dirname, "fixtures");
const fixture = (name) => JSON.parse(readFileSync(join(FIXTURES, `${name}.json`), "utf8"));

/** Refresh token seeded by the app's memory keyring (`src-tauri/src/e2e/mod.rs`). */
const REFRESH_TOKEN = "e2e-refresh-token";
const ACCESS_TOKEN = "e2e-access-token";

const json = (body, status = 200) => ({ status, body });
const page = (items) => ({ items, totalNumberOfItems: items.length, offset: 0, limit: 100 });
const V1 = "\\/api\\.tidal\\.com\\/v1";
const V2 = "\\/api\\.tidal\\.com\\/v2";
const OPEN = "\\/openapi\\.tidal\\.com\\/v2";
const route = (prefix, rest) => new RegExp(`^${prefix}/${rest}$`);

const tracks = fixture("tracks");
const album = fixture("album");
const findTrack = (id) => tracks.find((t) => t.id === Number(id));
/** 404 in TIDAL's error shape, for an id outside the catalog. */
const missing = () => json({ status: 404, userMessage: "not found" }, 404);

/** `[method, pattern, handler(match, url, body)]`, first match wins. */
const ROUTES = [
  [
    "POST",
    /^\/auth\.tidal\.com\/v1\/oauth2\/token$/,
    (_m, _url, body) =>
      new URLSearchParams(body).get("refresh_token") === REFRESH_TOKEN
        ? json({ access_token: ACCESS_TOKEN, expires_in: 86400, user: fixture("session") })
        : json({ error: "invalid_grant" }, 400),
  ],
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
  // Play log (#34): accepted and forgotten.
  ["POST", /^\/ec\.tidal\.com\/api\/event-batch$/, () => json({})],
];

export function startServer() {
  const unknown = [];
  const network = { down: false };
  const server = createServer((req, res) => {
    if (network.down) {
      req.socket.destroy();
      return;
    }
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      const url = new URL(req.url, "http://127.0.0.1");
      let answer = null;
      const authorized =
        url.pathname.startsWith("/auth.tidal.com/") ||
        req.headers.authorization === `Bearer ${ACCESS_TOKEN}`;
      for (const [method, pattern, handler] of ROUTES) {
        const match = req.method === method && pattern.exec(url.pathname);
        if (match) {
          answer = authorized ? handler(match, url, body) : json({ status: 401 }, 401);
          break;
        }
      }
      if (!answer) {
        unknown.push(`${req.method} ${url.pathname}`);
        answer = json({ status: 404, userMessage: "not in the e2e fixtures" }, 404);
      }
      res.writeHead(answer.status, { "content-type": "application/json" });
      res.end(JSON.stringify(answer.body));
    });
  });
  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      resolve({
        url: `http://127.0.0.1:${port}`,
        unknown,
        /** `down: true`: every request fails, as without a network (#310). */
        network,
        close: () => new Promise((done) => server.close(done)),
      });
    });
  });
}

// `node server.mjs`: run alone, to try the e2e build by hand.
if (import.meta.url === `file:///${process.argv[1].replaceAll("\\", "/")}`) {
  const { url, unknown } = await startServer();
  console.log(`SEAGLASS_E2E_SERVER=${url}`);
  setInterval(() => {
    while (unknown.length) console.log("unknown route:", unknown.shift());
  }, 500);
}
