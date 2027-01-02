// Script of the download page (site/src/components/DownloadCards.astro, gitea#517), served from
// public/: the server's CSP forbids inline scripts. /downloads.json is written when the site is
// built (scripts/publish-site.ps1, #232) from the manifests of the latest release, so visitors
// make no request to GitHub: { windows, android, linux, macos }, each the platform's manifest
// (version, url, size, notes). A card only appears if its platform is there with an HTTPS address.
const platforms = ["windows", "android", "linux", "macos"];
const isFr = (document.documentElement.lang || "").toLowerCase().startsWith("fr");

// The visitor's system (#48), whose card goes first. Android before Linux: its user agent says
// "Linux" too. An iPad says it is a Mac, but has a touchscreen. ChromeOS and iOS get no card of
// their own.
function detect() {
  const ua = navigator.userAgent;
  if (/Android/i.test(ua)) return "android";
  if (/Windows/i.test(ua)) return "windows";
  if (/CrOS|iPhone|iPad/i.test(ua)) return null;
  if (/Macintosh/i.test(ua)) return navigator.maxTouchPoints > 1 ? null : "macos";
  if (/Linux|X11/i.test(ua)) return "linux";
  return null;
}

function safeHttpsUrl(raw) {
  if (typeof raw !== "string") return null;
  let parsed;
  try {
    parsed = new URL(raw);
  } catch {
    return null;
  }
  if (parsed.protocol !== "https:" || parsed.username || parsed.password) return null;
  return parsed.href;
}

function show(id, m) {
  const href = safeHttpsUrl(m.url);
  const linkEl = document.getElementById(`${id}-link`);
  const metaEl = document.getElementById(`${id}-meta`);
  const cardEl = document.getElementById(id);
  if (!href || !linkEl || !metaEl || !cardEl) return false;
  linkEl.href = href;
  const mb = Number.isFinite(m.size) && m.size > 0 ? m.size / 1048576 : 0;
  const size = mb.toLocaleString(isFr ? "fr" : "en", { maximumFractionDigits: 1 });
  const unit = isFr ? "Mo" : "MB";
  metaEl.textContent = `Version ${String(m.version ?? "")} · ${size} ${unit}`;
  cardEl.hidden = false;
  return true;
}

function recommend(id) {
  const card = document.getElementById(id);
  card.classList.add("sg-recommended");
  card.querySelector(".sg-badge").hidden = false;
  document.getElementById("downloads").prepend(card);
}

// "What's new": notes of one platform's manifest (one "- …" line per change).
function showNotes(m) {
  if (typeof m.notes !== "string") return;
  const list = document.getElementById("notes");
  for (const line of m.notes.split(/\r?\n/)) {
    const text = line.replace(/^\s*-\s*/, "").trim();
    if (!text) continue;
    const item = document.createElement("li");
    item.textContent = text;
    list.append(item);
  }
  if (!list.childElementCount) return;
  document.getElementById("notes-title").textContent = isFr
    ? `Nouveautés de la version ${m.version}`
    : `What's new in ${m.version}`;
  document.getElementById("notes-card").hidden = false;
}

fetch("/downloads.json", { cache: "no-cache" })
  .then((r) => (r.ok ? r.json() : null))
  .catch(() => null)
  .then((data) => {
    const shown = platforms.map((id) => {
      const m = data && typeof data === "object" ? data[id] : null;
      return Boolean(m) && typeof m === "object" && show(id, m);
    });
    if (!shown.some(Boolean)) {
      document.getElementById("none").hidden = false;
      return;
    }
    const system = detect();
    const mine = system && shown[platforms.indexOf(system)] ? system : null;
    if (mine) recommend(mine);
    // Each manifest only holds the changes of its platform: the visitor's (none: no card), or the
    // first that has some.
    const noted = mine ?? platforms.find((id, i) => shown[i] && data[id].notes);
    if (noted) showNotes(data[noted]);
  });
