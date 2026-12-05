// Script of the download page (site/src/components/DownloadCards.astro, #517), served from
// public/: the server's CSP forbids inline scripts. Each platform is published on its own by
// its release script: its card only appears if its manifest is online and points to an HTTPS address.
// The button prefers the file attached to the GitHub release (#139, see `link`).
const platforms = ["windows", "android", "linux"];

// The visitor's system (#48), whose card goes first. Android before Linux: its user agent says
// "Linux" too. ChromeOS, macOS and iOS get no card of their own.
function detect() {
  const ua = navigator.userAgent;
  if (/Android/i.test(ua)) return "android";
  if (/Windows/i.test(ua)) return "windows";
  if (/CrOS|iPhone|iPad|Macintosh/i.test(ua)) return null;
  if (/Linux|X11/i.test(ua)) return "linux";
  return null;
}

// GitHub release links (#139), written by scripts/github-release.ps1: an entry is only used for
// the version its platform's manifest announces, so a release step still running, failed or
// absent (an instance without GitHub) leaves the update server's link. Never hides a card.
const github = fetch("/updates/github.json", { cache: "no-cache" })
  .then((r) => (r.ok ? r.json() : null))
  .catch(() => null);

function safeHttpsUrl(raw, expectedHost) {
  if (typeof raw !== "string") return null;
  let parsed;
  try {
    parsed = new URL(raw);
  } catch {
    return null;
  }
  if (parsed.protocol !== "https:" || parsed.username || parsed.password) return null;
  if (expectedHost && parsed.hostname !== expectedHost) return null;
  return parsed.href;
}

function link(id, m, links) {
  const entry = links && links[id];
  const githubUrl =
    entry && entry.version === m.version ? safeHttpsUrl(entry.url, "github.com") : null;
  return githubUrl ?? safeHttpsUrl(m.url);
}

function show(id, m, links) {
  const href = link(id, m, links);
  const linkEl = document.getElementById(`${id}-link`);
  const metaEl = document.getElementById(`${id}-meta`);
  const cardEl = document.getElementById(id);
  if (!href || !linkEl || !metaEl || !cardEl) return false;
  linkEl.href = href;
  const mb = Number.isFinite(m.size) && m.size > 0 ? m.size / 1048576 : 0;
  const size = mb.toLocaleString("en", { maximumFractionDigits: 1 });
  metaEl.textContent = `Version ${String(m.version ?? "")} · ${size} MB`;
  cardEl.hidden = false;
  return true;
}

function recommend(id) {
  const card = document.getElementById(id);
  card.classList.add("sg-recommended");
  card.querySelector(".sg-badge").hidden = false;
  document.getElementById("downloads").prepend(card);
}

// "What's new": notes of the Windows manifest (one "- …" line per change).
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
  document.getElementById("notes-title").textContent = `What's new in ${m.version}`;
  document.getElementById("notes-card").hidden = false;
}

Promise.all(
  platforms.map((id) =>
    fetch(`/updates/${id}.json`, { cache: "no-cache" })
      .then((r) => (r.ok ? r.json() : null))
      .then(async (m) => {
        if (!m || !safeHttpsUrl(m.url)) return false;
        if (!show(id, m, await github)) return false;
        if (id === "windows") showNotes(m);
        return true;
      })
      .catch(() => false),
  ),
).then((shown) => {
  if (!shown.some(Boolean)) {
    document.getElementById("none").hidden = false;
    return;
  }
  const mine = detect();
  if (mine && shown[platforms.indexOf(mine)]) recommend(mine);
});
