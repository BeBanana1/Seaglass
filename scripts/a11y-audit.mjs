// Accessibility audit (#113): axe-core on the UI preview without Tauri (mock backend, invented
// catalog `?demo=1`: no account data), in a headless Edge or Chrome driven over the DevTools
// protocol. axe-core is the only dependency (dev); Node's built-in WebSocket and fetch do the rest.
//
//   pnpm vite --port 1420 --strictPort        (in another terminal)
//   node scripts/a11y-audit.mjs [options]
//
// Options:
//   --themes=a,b       themes to audit (default: all of src/lib/bindings/Theme.ts)
//   --routes=a,b       views to audit, names of VIEWS below (default: all)
//   --contrast-only    only the `color-contrast` rule (fast pass over every theme)
//   --keyboard         instead of axe: Tab through each view and report focus stops without a
//                      visible indicator, focus on invisible elements, and traps
//                      (A11Y_DEBUG=1 prints the first stops of each view)
//   --jobs=N           pages audited at once, each in its own browser (default 1). A page waits
//                      the same time whatever N: the run is mostly waits (#144), so N browsers
//                      take about N times less (CI: 4)
//   --json=<file>      also writes every violation, with its nodes, as JSON
//   --fail             exit code 1 if a serious or critical violation is left
//
// Browser: SEAGLASS_BROWSER, otherwise Edge on Windows and `google-chrome` elsewhere.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const BROWSER =
  process.env.SEAGLASS_BROWSER ??
  (process.platform === "win32"
    ? "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"
    : "google-chrome");
const PREVIEW = process.env.SEAGLASS_PREVIEW ?? "http://localhost:1420/";
const COMMON = "demo=1&lang=en&eggs=off";
/** Main views: the query added to COMMON. */
const VIEWS = {
  home: "route=home",
  album: "route=album",
  artist: "route=artist",
  playlist: "route=playlist",
  library: "route=library",
  liked: "route=library&tab=tracks",
  search: "route=search",
  "settings-appearance": "route=settings&tab=appearance",
  "settings-playback": "route=settings&tab=playback",
  "settings-app": "route=settings&tab=app",
  nowplaying: "route=album&nowplaying=1",
  queue: "route=album&queue=1",
};
/** Longest wait for the preview to open the view of the URL (a cold dev server in CI). */
const READY_TIMEOUT_MS = 30_000;
// Once the view is open, lets it load its data and settle its entrance animations.
const SETTLE_MS = 1000;
/** Speed of the page's animations once settled (#221). */
const ANIMATION_RATE = 1000;
/** Rounds without a running entrance animation before the page counts as still (#221). */
const QUIET_ROUNDS = 3;
const ROUND_MS = 100;
const MAX_ROUNDS = 40;

const args = Object.fromEntries(
  process.argv.slice(2).map((a) => {
    const [k, v] = a.replace(/^--/, "").split("=");
    return [k, v ?? true];
  }),
);
const allThemes = [
  ...readFileSync(join(import.meta.dirname, "..", "src/lib/bindings/Theme.ts"), "utf8").matchAll(
    /"([\w-]+)"/g,
  ),
].map((m) => m[1]);
const themes = args.themes ? String(args.themes).split(",") : allThemes;
const views = args.routes ? String(args.routes).split(",") : Object.keys(VIEWS);
const jobs = Math.max(1, Math.floor(Number(args.jobs ?? 1)) || 1);
const axeSource = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const axeOptions = args["contrast-only"]
  ? { runOnly: { type: "rule", values: ["color-contrast"] }, resultTypes: ["violations"] }
  : { resultTypes: ["violations"] };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Presses Tab up to 150 times from the top of the page. Returns, as axe-like violations, the
 *  stops without a visible focus indicator (no outline and no box-shadow), the stops on an
 *  invisible element, and a trap (Tab no longer moves focus). */
async function tabThrough(send, evaluate) {
  const key = (type) =>
    send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  // Late renders (covers, lists) can move the sequential focus starting point: wait, then start
  // from the top of the document.
  await sleep(1000);
  await evaluate(`document.activeElement?.blur(); window.scrollTo(0, 0);
    document.body.setAttribute("tabindex", "-1"); document.body.focus();
    document.body.removeAttribute("tabindex"); true`);
  const stops = [];
  let previous = null;
  let stuck = 0;
  for (let i = 0; i < 150; i++) {
    await key("keyDown");
    await key("keyUp");
    await sleep(30);
    const stop = await evaluate(`(() => {
      const e = document.activeElement;
      if (!e || e === document.body) return null;
      const s = getComputedStyle(e);
      const r = e.getBoundingClientRect();
      const label = (e.getAttribute("aria-label") || e.title || e.textContent || "").trim().slice(0, 40);
      const path = [];
      for (let n = e; n && n !== document.body && path.length < 3; n = n.parentElement)
        path.unshift(n.tagName.toLowerCase() + [...n.classList].filter((c) => !c.startsWith("svelte-")).map((c) => "." + c).join(""));
      let hidden = r.width === 0 || r.height === 0;
      for (let n = e; n && !hidden; n = n.parentElement) {
        const ns = getComputedStyle(n);
        if (ns.visibility === "hidden" || ns.display === "none" || Number(ns.opacity) === 0) hidden = true;
      }
      return {
        target: path.join(" > "),
        label,
        ring: s.outlineStyle !== "none" && parseFloat(s.outlineWidth) > 0 || s.boxShadow !== "none",
        hidden,
      };
    })()`);
    if (!stop) continue;
    if (previous && stop.target === previous.target && stop.label === previous.label) {
      if (++stuck >= 3) {
        stops.push({ ...stop, trap: true });
        break;
      }
    } else stuck = 0;
    if (stops.length && stop.target === stops[0].target && stop.label === stops[0].label) break;
    stops.push(stop);
    previous = stop;
  }
  if (process.env.A11Y_DEBUG) process.stderr.write(`  ${stops.length} stops: ${stops.slice(0, 6).map((s) => s.label || s.target).join(" | ")}
`);
  const out = [];
  const pick = (id, impact, help, list) => {
    if (list.length)
      out.push({ id, impact, help, nodes: list.map((s) => ({ target: s.target, html: s.label })) });
  };
  pick("focus-no-indicator", "serious", "Focus stop without outline or box-shadow", stops.filter((s) => !s.ring && !s.hidden));
  pick("focus-hidden", "serious", "Focus lands on an invisible element", stops.filter((s) => s.hidden));
  pick("focus-trap", "critical", "Tab no longer moves focus", stops.filter((s) => s.trap));
  return out;
}

/** Starts a headless browser with its own profile and connects to its page. DevTools port 0:
 *  the browser picks a free port and writes it to `DevToolsActivePort` in its profile, so
 *  several browsers can run at once (`--jobs`) next to any other one. Returns `send`, `evaluate`
 *  and `close`. */
async function openBrowser() {
  const profile = mkdtempSync(join(tmpdir(), "seaglass-a11y-"));
  const child = spawn(
    BROWSER,
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "--force-color-profile=srgb",
      "--no-first-run",
      ...(process.platform === "linux" ? ["--no-sandbox"] : []),
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  let spawnError = null;
  child.on("error", (e) => (spawnError = e));
  let ws;
  let browserUrl;
  // Edge can relaunch itself and leave at once (seen on Windows with `__COMPAT_LAYER` set): the
  // process spawned here is then not the browser, and killing it would leave the browser running.
  // `Browser.close` ends the real one, wherever it runs.
  const close = async () => {
    ws?.close();
    if (browserUrl) {
      try {
        const b = new WebSocket(browserUrl);
        await new Promise((resolve, reject) => {
          b.addEventListener("open", resolve);
          b.addEventListener("error", reject);
        });
        const closed = new Promise((resolve) => b.addEventListener("close", resolve));
        b.send(JSON.stringify({ id: 1, method: "Browser.close" }));
        // Unref'd: once the browser is gone, this timer must not keep Node running 5 s more.
        await Promise.race([closed, new Promise((r) => setTimeout(r, 5000).unref())]);
      } catch {
        // Already gone.
      }
    }
    child.kill();
    await sleep(500);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 10 });
    } catch (e) {
      process.stderr.write(`could not remove ${profile}: ${e.message}\n`);
    }
  };
  try {
    // Until the page target exists: DevTools can answer with an empty list first (seen in CI).
    let page;
    for (let i = 0; i < 100 && !page && !spawnError; i++) {
      try {
        // The port, then the browser's path: read once both lines are written.
        const active = readFileSync(join(profile, "DevToolsActivePort"), "utf8");
        const [, port, path] = /^(\d+)\r?\n(\/devtools\/browser\/\S+)/.exec(active) ?? [];
        if (port) {
          browserUrl = `ws://127.0.0.1:${port}${path}`;
          const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
          page = targets.find((t) => t.type === "page");
        }
      } catch {
        // Not listening yet.
      }
      if (!page) await sleep(200);
    }
    if (!page) {
      const why = spawnError ? `: ${spawnError.message}` : "";
      throw new Error(`the browser did not start (${BROWSER})${why}`);
    }
    ws = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve);
      ws.addEventListener("error", reject);
    });
  } catch (e) {
    await close();
    throw e;
  }
  let lastId = 0;
  const pending = new Map();
  ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    pending.get(msg.id)?.(msg);
    pending.delete(msg.id);
  });
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = ++lastId;
      pending.set(id, (m) => (m.error ? reject(new Error(m.error.message)) : resolve(m.result)));
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? "evaluate");
    return result.value;
  };
  return { send, evaluate, close };
}

/** Audits one page in the browser of `send` / `evaluate`: its violations. */
async function auditPage({ send, evaluate }, theme, view) {
  // The preview marks the page once the view of the URL is open (`App.svelte`): before it, the
  // page is still the home page, and it passed for the view asked for (#221). The previous
  // page's mark goes first, in case it is still the one answering.
  await evaluate(`delete document.documentElement.dataset.preview; true`);
  await send("Page.navigate", { url: `${PREVIEW}?${COMMON}&theme=${theme}&${VIEWS[view]}` });
  const start = Date.now();
  for (;;) {
    // The previous page's context may be torn down during the navigation.
    const ready = await evaluate(`document.documentElement.dataset.preview === "ready"`).catch(
      () => false,
    );
    if (ready) break;
    if (Date.now() - start > READY_TIMEOUT_MS) {
      throw new Error(`${theme} ${view}: the preview did not open the view in time`);
    }
    await sleep(50);
  }
  await sleep(SETTLE_MS);
  // From here the page's animations run 1,000 times faster (the document timeline, which
  // also drives animations created later): a view that mounts late (cold dev server, parallel
  // jobs in CI) ends its entrance within a frame instead of being audited mid-fade (#221).
  await send("Animation.setPlaybackRate", { playbackRate: ANIMATION_RATE });
  // Entrance animations and transitions jump to their end state (`finish()`: a paused fade
  // left "Now playing" translucent, #221), round after round while elements or animations
  // still appear (a view mounted after the settling); then the looping ones are paused on
  // their first frame: the same still frame on every run.
  const rounds = await evaluate(`(async () => {
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    const loops = (a) => a.effect?.getTiming().iterations === Infinity;
    const running = () =>
      document.getAnimations().filter((a) => !loops(a) && a.playState !== "finished");
    let added = false;
    const observer = new MutationObserver(() => (added = true));
    observer.observe(document.body, { childList: true, subtree: true });
    let round = 0;
    for (let quiet = 0; quiet < ${QUIET_ROUNDS} && round < ${MAX_ROUNDS}; round++) {
      const once = running();
      for (const a of once) {
        try {
          a.finish();
        } catch {
          a.cancel();
        }
      }
      quiet = once.length || added ? 0 : quiet + 1;
      added = false;
      await sleep(${ROUND_MS});
    }
    observer.disconnect();
    for (const a of document.getAnimations().filter(loops)) {
      a.pause();
      a.currentTime = 0;
    }
    document.head.append(Object.assign(document.createElement("style"), {
      textContent: "*,*::before,*::after{transition:none!important}",
    }));
    return round;
  })()`);
  if (process.env.A11Y_DEBUG) {
    process.stderr.write(`${theme} ${view}: still after ${rounds} rounds\n`);
  }
  if (args.keyboard) {
    const violations = await tabThrough(send, evaluate);
    process.stderr.write(`${theme} ${view}: keyboard\n`);
    return violations;
  }
  await evaluate(`${axeSource}; true`);
  const violations = await evaluate(`axe.run(document, ${JSON.stringify(axeOptions)}).then((r) =>
    r.violations.map((v) => ({
      id: v.id,
      impact: v.impact,
      help: v.help,
      nodes: v.nodes.map((n) => ({
        target: n.target.join(" "),
        html: n.html.slice(0, 160),
        summary: n.failureSummary,
        contrast: n.any.find((c) => c.id === "color-contrast")?.data ?? null,
      })),
    })))`);
  process.stderr.write(`${theme} ${view}: ${violations.length} rule(s)\n`);
  return violations;
}

try {
  await fetch(PREVIEW);
} catch {
  throw new Error(`no preview at ${PREVIEW}: run pnpm vite --port 1420 --strictPort`);
}

// Every theme × view, taken in order by `jobs` workers, one browser each. Results are kept by
// page, so the summary and the JSON keep the order of a run with one browser.
const pages = themes.flatMap((theme) => views.map((view) => ({ theme, view })));
const results = pages.map(() => []);
let next = 0;
let failed = false;
async function worker() {
  let browser;
  try {
    browser = await openBrowser();
    await browser.send("Page.enable");
    await browser.send("Emulation.setDeviceMetricsOverride", {
      width: 1280,
      height: 800,
      deviceScaleFactor: 1,
      mobile: false,
    });
    while (!failed && next < pages.length) {
      const i = next++;
      const { theme, view } = pages[i];
      results[i] = (await auditPage(browser, theme, view)).map((v) => ({ theme, view, ...v }));
    }
  } catch (e) {
    // The other workers stop after their current page.
    failed = true;
    throw e;
  } finally {
    await browser?.close();
  }
}
const outcomes = await Promise.allSettled(
  Array.from({ length: Math.min(jobs, pages.length) }, worker),
);
const error = outcomes.find((o) => o.status === "rejected");
if (error) throw error.reason;

/** Violations, one entry per rule, view and theme. */
const found = results.flat();

// Summary by rule: impact, how many nodes, where, and one example.
const byRule = new Map();
for (const f of found) {
  const r = byRule.get(f.id) ?? { impact: f.impact, help: f.help, nodes: 0, where: new Set(), example: f.nodes[0] };
  r.nodes += f.nodes.length;
  r.where.add(`${f.theme}/${f.view}`);
  byRule.set(f.id, r);
}
const order = { critical: 0, serious: 1, moderate: 2, minor: 3 };
for (const [id, r] of [...byRule].sort((a, b) => order[a[1].impact] - order[b[1].impact])) {
  console.log(`\n[${r.impact}] ${id}: ${r.help} (${r.nodes} nodes, ${r.where.size} theme/view)`);
  console.log(`  e.g. ${r.example.target}  ${r.example.html}`);
}
if (args.json) writeFileSync(String(args.json), JSON.stringify(found, null, 1));
const blocking = found.filter((f) => f.impact === "serious" || f.impact === "critical");
console.log(`\n${found.length} violation(s), ${blocking.length} serious or critical`);
if (args.fail && blocking.length) process.exit(1);
