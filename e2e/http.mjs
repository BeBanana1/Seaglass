// HTTP side of the fake TIDAL servers: the end-to-end tests' one (`server.mjs`) and the demo
// app's (`demo/server.mjs`). The `e2e` build sends every TIDAL request here as
// `http://127.0.0.1:<port>/<host>/<path>` (`src-tauri/src/tidal/e2e.rs`). Bodies are never logged.
import { createServer } from "node:http";

/** Refresh token seeded by the app's memory keyring (`src-tauri/src/e2e/mod.rs`). */
const REFRESH_TOKEN = "e2e-refresh-token";
const ACCESS_TOKEN = "e2e-access-token";

export const V1 = "\\/api\\.tidal\\.com\\/v1";
export const V2 = "\\/api\\.tidal\\.com\\/v2";
export const OPEN = "\\/openapi\\.tidal\\.com\\/v2";
export const route = (prefix, rest) => new RegExp(`^${prefix}/${rest}$`);

/** `body`: sent as JSON, or as it is when it is a `Buffer`; `null`: no body. */
export const json = (body, status = 200, headers = {}) => ({ status, body, headers });
/** 404 in TIDAL's error shape, for an id outside the catalog. */
export const missing = () => json({ status: 404, userMessage: "not found" }, 404);

/** Token request, for the account `session` (`{userId, countryCode}`). */
export const tokenRoute = (session) => [
  "POST",
  /^\/auth\.tidal\.com\/v1\/oauth2\/token$/,
  (_m, _url, body) =>
    new URLSearchParams(body).get("refresh_token") === REFRESH_TOKEN
      ? json({ access_token: ACCESS_TOKEN, expires_in: 86400, user: session })
      : json({ error: "invalid_grant" }, 400),
];

/** Play log (#34): every listen accepted, in the SQS XML the app reads (`tidal/playlog.rs`), then
 *  forgotten. Without its id in the answer, the app would send a listen again and again. */
export const playLogRoute = [
  "POST",
  /^\/ec\.tidal\.com\/api\/event-batch$/,
  (_m, _url, body) => {
    const accepted = [...new URLSearchParams(body)]
      .filter(([name]) => /^SendMessageBatchRequestEntry\.\d+\.Id$/.test(name))
      .map(([, id]) => id.replace(/[^\w-]/g, ""))
      .map((id) => `<SendMessageBatchResultEntry><Id>${id}</Id></SendMessageBatchResultEntry>`);
    const xml =
      "<SendMessageBatchResponse><SendMessageBatchResult>" +
      `${accepted.join("")}</SendMessageBatchResult></SendMessageBatchResponse>`;
    return json(Buffer.from(xml), 200, { "content-type": "text/xml" });
  },
];

/** Asked without the account's token: the token itself, and the covers, which the page loads. */
const PUBLIC = /^\/(auth|resources)\.tidal\.com\//;

function answerTo(routes, req, url, body) {
  const authorized =
    PUBLIC.test(url.pathname) || req.headers.authorization === `Bearer ${ACCESS_TOKEN}`;
  for (const [method, pattern, handler] of routes) {
    const match = req.method === method && pattern.exec(url.pathname);
    if (match) return authorized ? handler(match, url, body, req) : json({ status: 401 }, 401);
  }
  return null;
}

/**
 * Serves `routes`, `[method, pattern, handler(match, url, body, req)]`, first match wins. Any
 * other route answers 404 and is recorded in `unknown`. `port` 0: any free one.
 */
export function serve(routes, port = 0) {
  const unknown = [];
  const network = { down: false };
  const server = createServer((req, res) => {
    if (network.down) {
      req.socket.destroy();
      return;
    }
    let body = "";
    // Decoded as one text: a character can be cut between two chunks.
    req.setEncoding("utf8");
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      const url = new URL(req.url, "http://127.0.0.1");
      let answer = answerTo(routes, req, url, body);
      if (!answer) {
        unknown.push(`${req.method} ${url.pathname}`);
        answer = json({ status: 404, userMessage: "not known by the fake server" }, 404);
      }
      const raw = answer.body === null || Buffer.isBuffer(answer.body);
      res.writeHead(answer.status, { "content-type": "application/json", ...answer.headers });
      res.end(raw ? answer.body : JSON.stringify(answer.body));
    });
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => {
      resolve({
        url: `http://127.0.0.1:${server.address().port}`,
        unknown,
        /** `down: true`: every request fails, as without a network (#310). */
        network,
        close: () => new Promise((done) => server.close(done)),
      });
    });
  });
}

/** Prints the routes nobody serves, as they come: for a server run by hand. */
export function printUnknown({ unknown }) {
  return setInterval(() => {
    while (unknown.length) console.log("unknown route:", unknown.shift());
  }, 500);
}
