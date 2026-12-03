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
const DEBUG_PORT = 9334;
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
// Lets the page load and settle its entrance animations.
const SETTLE_MS = 1500;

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

const profile = mkdtempSync(join(tmpdir(), "seaglass-a11y-"));
const browser = spawn(BROWSER, [
  "--headless=new",
  `--remote-debugging-port=${DEBUG_PORT}`,
  `--user-data-dir=${profile}`,
  "--force-color-profile=srgb",
  "--no-first-run",
  ...(process.platform === "linux" ? ["--no-sandbox"] : []),
  "about:blank",
]);

/** Violations, one entry per rule, view and theme. */
const found = [];
try {
  // Until the page target exists: DevTools can answer with an empty list first (seen in CI).
  let page;
  for (let i = 0; i < 100 && !page; i++) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${DEBUG_PORT}/json/list`)).json();
      page = targets.find((t) => t.type === "page");
    } catch {
      // Not listening yet.
    }
    if (!page) await sleep(200);
  }
  if (!page) throw new Error(`the browser did not start (${BROWSER})`);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve);
    ws.addEventListener("error", reject);
  });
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

  try {
    await fetch(PREVIEW);
  } catch {
    throw new Error(`no preview at ${PREVIEW}: run pnpm vite --port 1420 --strictPort`);
  }
  await send("Page.enable");
  await send("Emulation.setDeviceMetricsOverride", {
    width: 1280,
    height: 800,
    deviceScaleFactor: 1,
    mobile: false,
  });
  for (const theme of themes) {
    for (const view of views) {
      await send("Page.navigate", { url: `${PREVIEW}?${COMMON}&theme=${theme}&${VIEWS[view]}` });
      await sleep(SETTLE_MS);
      // Entrance animations finish first (a view mounted late would otherwise be frozen at
      // opacity 0, and skipped), then the looping ones are paused: a still frame.
      await evaluate(`(async () => {
        await sleep(0);
        async function sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
        for (let i = 0; i < 3; i++) {
          const once = document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity);
          await Promise.race([Promise.all(once.map((a) => a.finished.catch(() => {}))), sleep(3000)]);
          await sleep(200);
        }
        for (const a of document.getAnimations()) a.pause();
        document.head.append(Object.assign(document.createElement("style"), {
          textContent: "*,*::before,*::after{transition:none!important}",
        }));
        return true;
      })()`);
      if (args.keyboard) {
        for (const f of await tabThrough(send, evaluate)) found.push({ theme, view, ...f });
        process.stderr.write(`${theme} ${view}: keyboard
`);
        continue;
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
      for (const v of violations) found.push({ theme, view, ...v });
      process.stderr.write(`${theme} ${view}: ${violations.length} rule(s)\n`);
    }
  }
  ws.close();
} finally {
  browser.kill();
  await sleep(500);
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
}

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
