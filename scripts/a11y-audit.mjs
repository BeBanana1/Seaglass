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
//   --accent=c8ff00    with this accent color chosen, in every theme (#520); `cover`: that of the cover (#528)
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
// The browser and the still frame: `preview-browser.mjs` (SEAGLASS_BROWSER picks another browser).
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { allThemes, args, eachPage, openStill, sleep } from "./preview-browser.mjs";

const PREVIEW = process.env.SEAGLASS_PREVIEW ?? "http://localhost:1420/";
const COMMON = `demo=1&lang=en&eggs=off${args.accent ? `&accent=${args.accent}` : ""}`;
/** Main views: the query added to COMMON. */
const VIEWS = {
  home: "route=home",
  album: "route=album",
  artist: "route=artist",
  playlist: "route=playlist",
  library: "route=library",
  // Tree of the sidebar open on a folder, which is the page shown (#469).
  tree: "route=folder&folders=1&tree=1",
  liked: "route=library&tab=tracks",
  // Past 500 tracks, only the rows around the screen exist (#345).
  "liked-long": "route=library&tab=tracks&long=1500",
  search: "route=search",
  "settings-themes": "route=settings&tab=themes",
  "settings-display": "route=settings&tab=display",
  "settings-playback": "route=settings&tab=playback",
  // With the accounts of the Discord presence (#498).
  "settings-connections": "route=settings&tab=connections&discord=accounts",
  "settings-system": "route=settings&tab=system",
  "settings-data": "route=settings&tab=data",
  "settings-about": "route=settings&tab=about",
  nowplaying: "route=album&nowplaying=1",
  queue: "route=album&queue=1",
  // "What's new" dialog, with the highlights of the next version (#515).
  whatsnew: "route=home&whatsnew=1",
};
// Once the view is open, lets it load its data and settle its entrance animations.
const SETTLE_MS = 1000;

const themes = args.themes ? String(args.themes).split(",") : allThemes;
const views = args.routes ? String(args.routes).split(",") : Object.keys(VIEWS);
const jobs = Math.max(1, Math.floor(Number(args.jobs ?? 1)) || 1);
const axeSource = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const axeOptions = args["contrast-only"]
  ? { runOnly: { type: "rule", values: ["color-contrast"] }, resultTypes: ["violations"] }
  : { resultTypes: ["violations"] };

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

/** Audits one page in the browser of `send` / `evaluate`: its violations. */
async function auditPage({ send, evaluate }, theme, view) {
  const url = `${PREVIEW}?${COMMON}&theme=${theme}&${VIEWS[view]}`;
  const rounds = await openStill({ send, evaluate }, url, SETTLE_MS);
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
await eachPage(pages, jobs, async (browser, { theme, view }, i) => {
  await browser.send("Emulation.setDeviceMetricsOverride", {
    width: 1280,
    height: 800,
    deviceScaleFactor: 1,
    mobile: false,
  });
  results[i] = (await auditPage(browser, theme, view)).map((v) => ({ theme, view, ...v }));
});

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
