// Local preview of the built site (`pnpm build` then `pnpm preview`) under the server's real
// headers (Caddy block in docs/release.md), so a CSP violation shows up in the browser console
// before publishing. /updates/* is fetched from the live server: the download page shows the
// published versions.
import { createServer } from "node:http";
import { readFile, realpath, stat } from "node:fs/promises";
import { dirname, extname, join, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const dist = await realpath(join(dirname(fileURLToPath(import.meta.url)), "..", "dist"));
const port = Number(process.env.PORT ?? 4321);
const LIVE = "https://seaglass.bebanana.ch";
const CSP =
  "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; " +
  "base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
// The app demo (/try/, #28): built by Vite, not by Astro, and Svelte writes `style` attributes;
// it also draws a few images as `data:` (theme effects). Same as the Caddy block.
const TRY_CSP =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; " +
  "img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".webp": "image/webp",
  ".json": "application/json",
  ".xml": "application/xml",
};

function insideDist(resolved) {
  return resolved === dist || resolved.startsWith(dist + sep);
}

async function file(candidate) {
  const real = await realpath(candidate).catch(() => null);
  if (!real || !insideDist(real)) return null;
  const info = await stat(real).catch(() => null);
  if (info?.isDirectory()) return file(join(real, "index.html"));
  return info?.isFile() ? real : null;
}

createServer(async (req, res) => {
  const url = new URL(req.url ?? "/", "http://localhost");
  res.setHeader("Content-Security-Policy", url.pathname.startsWith("/try/") ? TRY_CSP : CSP);
  res.setHeader("X-Content-Type-Options", "nosniff");
  if (url.pathname.startsWith("/updates/")) {
    const live = await fetch(LIVE + url.pathname).catch(() => null);
    res.writeHead(live?.status ?? 502, { "Content-Type": "application/json" });
    res.end(live ? Buffer.from(await live.arrayBuffer()) : "");
    return;
  }
  let decoded;
  try {
    decoded = decodeURIComponent(url.pathname);
  } catch {
    res.writeHead(400);
    res.end("Bad request");
    return;
  }
  const rel = decoded.replace(/^[/\\]+/, "");
  const path = await file(resolve(dist, rel));
  if (!path) {
    res.writeHead(404, { "Content-Type": types[".html"] });
    res.end(await readFile(join(dist, "404.html")));
    return;
  }
  res.writeHead(200, { "Content-Type": types[extname(path)] ?? "application/octet-stream" });
  res.end(await readFile(path));
}).listen(port, () => console.log(`preview on http://localhost:${port}/`));
