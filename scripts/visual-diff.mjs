// Visual comparison: the same views of the UI preview, captured on a base commit and on the
// working tree, on the same machine and with the same browser, then compared pixel by pixel. No
// reference image in the repository: fonts and rendering differ from one machine to another, and
// 40 themes would make them change all the time. Preview without Tauri, invented catalog
// (`?demo=1`): no account data.
//
//   node scripts/visual-diff.mjs --base=origin/main [options]
//
// Options:
//   --out=<file>     report, a single HTML page: before, after, difference (default
//                    visual-report.html)
//   --pages=a,b      only the pages whose name contains one of these (`album`, `bauhaus`...)
//   --jobs=N         browsers at once (default 4)
//   --list           only prints the names of the pages
//   --allow          exit code 0 even with differences (accepted change)
//
// The base is checked out in a temporary worktree, removed at the end, also when interrupted
// (Ctrl+C). Exit code 1 if a page changed. Browser: `preview-browser.mjs`.
import { execFileSync, execSync, spawn } from "node:child_process";
import { appendFileSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import pixelmatch from "pixelmatch";
import { PNG } from "pngjs";
import { allThemes, args, closeBrowsers, eachPage, openStill, sleep } from "./preview-browser.mjs";

const ROOT = join(import.meta.dirname, "..");
const COMMON = "demo=1&lang=en&eggs=off&paused=1";
/** Once the view is open. Shorter than the audit's: a page that was not settled yet is captured
 *  again (`ATTEMPTS`). */
const SETTLE_MS = 300;
/** Perceived color difference from which a pixel counts, 0 to 1 (pixelmatch's default). */
const THRESHOLD = 0.1;
/** Changed pixels from which a page counts as changed: a few come from blurs and gradients. */
const MIN_PIXELS = 20;
/** A page that differs is captured again on both sides, until the same difference is seen twice in
 *  a row: a real change stays, a late cover or animation does not. */
const ATTEMPTS = 3;
/** Pages shown with their images in the report, the others are only named. */
const MAX_SHOWN = 40;

const DESKTOP = { width: 1280, height: 800 };
const TALL = { width: 1280, height: 1600 };
const PHONE = { width: 412, height: 915, mobile: true };
const page = (name, query, size) => ({ name, query, size });
const PAGES = [
  // Default theme: every view, in a tall window that shows most of it.
  ...Object.entries({
    home: "route=home",
    album: "route=album",
    artist: "route=artist",
    playlist: "route=playlist",
    library: "route=library",
    "library-tree": "route=folder&folders=1&tree=1",
    "library-albums": "route=library&tab=albums",
    "library-later": "route=library&tab=later",
    liked: "route=library&tab=tracks",
    search: "route=search",
    stats: "route=stats",
    "settings-themes": "route=settings&tab=themes",
    "settings-display": "route=settings&tab=display",
    "settings-playback": "route=settings&tab=playback",
    "settings-connections": "route=settings&tab=connections",
    "settings-system": "route=settings&tab=system",
    "settings-data": "route=settings&tab=data",
    "settings-about": "route=settings&tab=about",
    nowplaying: "route=album&nowplaying=1",
    queue: "route=album&queue=1",
    whatsnew: "route=home&whatsnew",
  }).map(([view, query]) => page(`seaglass ${view}`, `theme=seaglass&${query}`, TALL)),
  // Phone layout.
  ...Object.entries({
    home: "route=home",
    album: "route=album",
    library: "route=library",
    "library-albums": "route=library&tab=albums",
    "library-later": "route=library&tab=later",
    "settings-connections": "route=settings&tab=connections",
    nowplaying: "route=album&nowplaying=1",
  }).map(([view, query]) =>
    page(`android ${view}`, `theme=seaglass&platform=android&${query}`, PHONE),
  ),
  // The other themes override the components by class name: the views they dress the most.
  ...allThemes
    .filter((theme) => theme !== "seaglass")
    .flatMap((theme) => [
      page(`${theme} home`, `theme=${theme}&route=home`, DESKTOP),
      page(`${theme} album`, `theme=${theme}&route=album`, DESKTOP),
      page(`${theme} nowplaying`, `theme=${theme}&route=album&nowplaying=1`, DESKTOP),
    ]),
];

const wanted = args.pages ? String(args.pages).split(",") : null;
const pages = PAGES.filter((p) => !wanted || wanted.some((w) => p.name.includes(w)));
if (args.list) {
  console.log(pages.map((p) => p.name).join("\n"));
  process.exit(0);
}
if (!args.base || args.base === true) throw new Error("--base=<commit> is required");
if (!pages.length) throw new Error("no page matches --pages");
if (args.out === true || args.out === "") throw new Error("--out needs a file: --out=<file>");

const git = (...a) => execFileSync("git", a, { cwd: ROOT, encoding: "utf8" }).trim();
const started = Date.now();
const log = (text) =>
  process.stderr.write(`[${((Date.now() - started) / 1000).toFixed(0).padStart(3)} s] ${text}\n`);

// --- Previews ----------------------------------------------------------------------------
const freePort = () =>
  new Promise((resolve) => {
    const server = createServer().listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

const servers = [];
/** Vite dev server of `dir`; its address once it answers. */
async function preview(dir) {
  const port = await freePort();
  if (cleaning) throw new Error("stopping");
  // Vite itself, not `pnpm vite`: killing the wrapper would leave the server running.
  const child = spawn(
    process.execPath,
    [join(dir, "node_modules/vite/bin/vite.js"), "--port", String(port), "--strictPort"],
    { cwd: dir, stdio: ["ignore", "ignore", "pipe"] },
  );
  let errors = "";
  child.stderr.on("data", (d) => (errors += d));
  servers.push(child);
  const url = `http://127.0.0.1:${port}/`;
  for (let i = 0; i < 150; i++) {
    if (child.exitCode !== null) break;
    if (
      await fetch(url).then(
        (r) => r.ok,
        () => false,
      )
    )
      return url;
    await sleep(200);
  }
  throw new Error(`the preview of ${dir} did not start: ${errors}`);
}

// --- Captures ----------------------------------------------------------------------------
/** Same draw on both sides: the featured album of the home page is picked at random. */
const FIXED_RANDOM = `{ let s = 1; Math.random = () => {
  s = (s + 0x6d2b79f5) | 0;
  let t = Math.imul(s ^ (s >>> 15), 1 | s);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}; }`;

async function capture(browser, base, { query, size }) {
  await browser.send("Emulation.setDeviceMetricsOverride", {
    deviceScaleFactor: 1,
    mobile: false,
    ...size,
  });
  await openStill(browser, `${base}?${COMMON}&${query}`, SETTLE_MS);
  await browser.evaluate(`(async () => {
    // The version of the header is not the same on both sides.
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n; (n = texts.nextNode()); )
      if (/^\\s*v?\\d+\\.\\d+\\.\\d+(\\+dev)?\\s*$/.test(n.data)) n.data = "v0.0.0";
    await document.fonts.ready;
    for (let i = 0; i < 60 && [...document.images].some((im) => !im.complete); i++)
      await new Promise((r) => setTimeout(r, 50));
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  })()`);
  const { data } = await browser.send("Page.captureScreenshot", { format: "png" });
  return PNG.sync.read(Buffer.from(data, "base64"));
}

/** Changed pixels, the image that shows them, and the area they cover. */
function compare(before, after) {
  const { width, height } = after;
  const diff = new PNG({ width, height });
  const options = { threshold: THRESHOLD, alpha: 0.25, diffColor: [235, 0, 60] };
  const count = pixelmatch(before.data, after.data, diff.data, width, height, options);
  let [left, top, right, bottom] = [width, height, 0, 0];
  for (let y = 0, i = 0; y < height; y++)
    for (let x = 0; x < width; x++, i += 4)
      if (diff.data[i] === 235 && diff.data[i + 1] === 0 && diff.data[i + 2] === 60) {
        left = Math.min(left, x);
        right = Math.max(right, x);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y);
      }
  return { count, diff, box: { left, top, right, bottom } };
}

/** PNG of the changed area with some margin, as a `data:` address. */
function crop(image, { left, top, right, bottom }) {
  const margin = 60;
  const x = Math.max(0, left - margin);
  const y = Math.max(0, top - margin);
  const width = Math.min(image.width, right + margin) - x;
  const height = Math.min(image.height, bottom + margin) - y;
  const part = new PNG({ width, height });
  PNG.bitblt(image, part, x, y, width, height, 0, 0);
  return `data:image/png;base64,${PNG.sync.write(part).toString("base64")}`;
}

// --- Report ------------------------------------------------------------------------------
/** The subject of a commit goes into the page: `<key>` in it must not open a tag. */
const escapeHtml = (text) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

function report(changed, total, from) {
  const percent = (c) => ((100 * c.count) / (c.before.width * c.before.height)).toFixed(2);
  const shown = changed.slice(0, MAX_SHOWN).map(
    (c) => `<section><h2>${c.name} <small>${c.count} px, ${percent(c)} %</small></h2><div>
<figure><figcaption>Before</figcaption><img src="${crop(c.before, c.box)}"></figure>
<figure><figcaption>After</figcaption><img src="${crop(c.after, c.box)}"></figure>
<figure><figcaption>Difference</figcaption><img src="${crop(c.diff, c.box)}"></figure></div></section>`,
  );
  const rest = changed.slice(MAX_SHOWN).map((c) => `<li>${c.name} (${c.count} px)</li>`);
  return `<!doctype html><html lang="en"><meta charset="utf-8"><title>Visual comparison</title>
<style>body{margin:24px;font:15px system-ui;color:#e8eeee;background:#14191b}h2{font-size:17px}
small{font-weight:400;color:#9fb0b0}section>div{display:flex;gap:12px}figure{flex:1;min-width:0;margin:0}
figcaption{margin-bottom:4px;color:#9fb0b0}img{max-width:100%;border:1px solid #3a4548}</style>
<h1>${changed.length} of ${total} pages changed</h1><p>Compared with ${escapeHtml(from)}. Images are cropped to
the changed area.</p>${shown.join("\n")}${rest.length ? `<h2>Also changed</h2><ul>${rest.join("")}</ul>` : ""}</html>`;
}

// --- Run ---------------------------------------------------------------------------------
const commit = git("rev-parse", "--verify", "--end-of-options", `${args.base}^{commit}`);
const from = git("log", "-1", "--format=%h %s", commit);
const tempDir = mkdtempSync(join(tmpdir(), "seaglass-visual-"));
const baseDir = join(tempDir, "base");
const results = [];

/** Set once the cleanup has started: at the end, or when interrupted. */
let cleaning = null;
const cleanUp = () => (cleaning ??= removeAll());
async function removeAll() {
  for (const s of servers) s.kill();
  await closeBrowsers();
  await sleep(300);
  // A failure here must not hide the one that led here (a worktree that could not be added).
  try {
    git("worktree", "remove", "--force", baseDir);
  } catch (e) {
    log(`worktree not removed: ${e.message.split("\n")[0]}`);
  }
  try {
    rmSync(tempDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  } catch (e) {
    log(`${tempDir} not removed: ${e.message}`);
  }
}
for (const [signal, code] of [
  ["SIGINT", 130],
  ["SIGTERM", 143],
]) {
  process.on(signal, () => {
    if (!cleaning) log(`${signal}: cleaning up`);
    void cleanUp().finally(() => process.exit(code));
  });
}

try {
  git("worktree", "add", "--detach", "--quiet", baseDir, commit);
  // A shell on Windows, where pnpm is a `.cmd`: one fixed string, nothing to escape.
  execSync("pnpm install --frozen-lockfile --prefer-offline --ignore-scripts", {
    cwd: baseDir,
    stdio: "ignore",
  });
  log(`base ready (${from})`);
  const [before, after] = await Promise.all([preview(baseDir), preview(ROOT)]);
  log(`previews ready, ${pages.length} pages`);
  let retried = 0;
  const fixed = new WeakSet();
  await eachPage(pages, Math.max(1, Number(args.jobs ?? 4) || 1), async (browser, p, i) => {
    if (!fixed.has(browser)) {
      await browser.send("Page.addScriptToEvaluateOnNewDocument", { source: FIXED_RANDOM });
      // Their length follows what is loaded below the window (seen in CI, on an unchanged tree).
      await browser.send("Emulation.setScrollbarsHidden", { hidden: true });
      fixed.add(browser);
    }
    let previous = null;
    for (let attempt = 1; attempt <= ATTEMPTS; attempt++) {
      const images = {
        before: await capture(browser, before, p),
        after: await capture(browser, after, p),
      };
      const found = compare(images.before, images.after);
      results[i] = found.count < MIN_PIXELS ? null : { name: p.name, ...images, ...found };
      if (!results[i] || found.count === previous) break;
      previous = found.count;
      retried++;
    }
  });
  log(`compared, ${retried} capture(s) with a difference`);
} finally {
  await cleanUp();
}

const changed = results.filter(Boolean);
const out = String(args.out ?? "visual-report.html");
const summary = changed.length
  ? `${changed.length} of ${pages.length} pages changed:\n${changed.map((c) => `- ${c.name} (${c.count} px)`).join("\n")}`
  : `No visible change on ${pages.length} pages.`;
console.log(summary);
if (changed.length) {
  writeFileSync(out, report(changed, pages.length, from));
  log(`report: ${out}`);
}
if (process.env.GITHUB_STEP_SUMMARY) {
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Visual comparison\n\n${summary}\n`);
}
process.exit(changed.length && !args.allow ? 1 : 0);
