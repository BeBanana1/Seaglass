// --- Shared helpers ------------------------------------------------------------

const $ = (id) => document.getElementById(id);
const CODE_KEY = "seaglass-remote-code";
/** The code's sealing key (#227), kept next to the code so PBKDF2 runs once per code. */
const LAN_KEY = "seaglass-remote-key";
const SEARCH_DELAY = 400;

let code = localStorage.getItem(CODE_KEY) || "";
/** `{ code, key, id }`: the sealing key of `code`, once derived. */
let lan = null;
/** PC's clock minus this phone's, in ms, learned from a `clock` refusal. */
let clockOffset = 0;
let events = null;
let state = null;
/** Moment `state.position` was received, to advance the bar between two sends. */
let receivedAt = 0;
/** The finger is on a slider: the received state does not move it. */
let dragging = { position: false, volume: false };

class ApiError extends Error {
  constructor(kind) {
    super(kind);
    this.kind = kind;
  }
}

/** The key kept for `code`, if any. */
function storedKey() {
  try {
    const kept = JSON.parse(localStorage.getItem(LAN_KEY) || "null");
    const key = kept && kept.code === code && SeaglassSealed.fromHex(kept.key);
    if (key && key.length === 32 && /^[0-9a-f]{32}$/.test(kept.id)) return { code, key, id: kept.id };
  } catch {
    // Unreadable: derived again.
  }
  return null;
}

/** Kept once the PC accepted it (`join`), so a wrong code is never kept. */
function keepKey() {
  if (lan?.code !== code) return;
  const kept = { code, key: SeaglassSealed.toHex(lan.key), id: lan.id };
  localStorage.setItem(LAN_KEY, JSON.stringify(kept));
}

function forgetCode() {
  localStorage.removeItem(CODE_KEY);
  localStorage.removeItem(LAN_KEY);
  code = "";
  lan = null;
}

async function lanKey() {
  if (lan?.code === code) return lan;
  const forCode = code;
  const found = storedKey() || { code: forCode, ...(await SeaglassSealed.deriveKey(forCode)) };
  if (forCode === code) lan = found;
  return found;
}

/**
 * Call to the PC, sealed (#227) as the linked phone's are (#220, `handoff/lan.rs`): the code
 * never travels in clear on the local network. Same request inside as in plain HTTP.
 */
async function api(path, body) {
  let key;
  try {
    key = await lanKey();
  } catch {
    throw new ApiError("backend");
  }
  const plain = JSON.stringify(body || {});
  for (const retry of [false, true]) {
    const request = { at: Date.now() + clockOffset, path: `/api/${path}`, code: key.code, body: plain };
    const { packet, nonce } = SeaglassSealed.seal(key.key, request);
    let res;
    try {
      res = await fetch("api/sealed", {
        method: "POST",
        headers: { "Content-Type": "application/octet-stream", "X-Jam-Lan": key.id },
        body: packet,
      });
    } catch {
      throw new ApiError("network");
    }
    if (res.ok) {
      let answer = null;
      try {
        answer = SeaglassSealed.open(key.key, nonce, new Uint8Array(await res.arrayBuffer()));
      } catch {
        throw new ApiError("network");
      }
      if (!answer) throw new ApiError("backend");
      let data = {};
      try {
        data = JSON.parse(answer.body) || {};
      } catch {
        // Empty or not JSON: nothing to read.
      }
      // Clocks out of step: once more with the PC's time. Only from a sealed answer (#270):
      // anyone on the network could send a plain one.
      if (answer.status === 409 && data.error === "clock" && !retry && Number.isFinite(data.now)) {
        clockOffset = data.now - Date.now();
        continue;
      }
      if (answer.status < 200 || answer.status > 299) throw new ApiError(data.error || "backend");
      return data;
    }
    const data = await res.json().catch(() => ({}));
    throw new ApiError(data.error || "backend");
  }
  throw new ApiError("backend");
}

function message(kind) {
  return (
    {
      code: t.errCode,
      blocked: t.errBlocked,
      slow: t.errSlow,
      network: t.errNetwork,
      empty: t.errEmpty,
    }[kind] || t.errBackend
  );
}

/** Code refused (changed from the computer) or address blocked: back to the code screen. */
function lostAccess(e) {
  if (!["code", "blocked"].includes(e.kind)) return false;
  forgetCode();
  showJoin(message(e.kind));
  return true;
}

/** Command; the error is shown at the bottom of the screen. */
async function send(path, body) {
  try {
    return await api(path, body);
  } catch (e) {
    if (!lostAccess(e)) toast(message(e.kind));
    return null;
  }
}

let toastTimer = null;
function toast(text) {
  const node = $("toast");
  node.textContent = text;
  node.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (node.hidden = true), 3000);
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function cover(url) {
  if (!url) return el("div", "cover-empty");
  const img = el("img");
  img.src = url;
  img.alt = "";
  img.loading = "lazy";
  return img;
}

function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rest = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${rest}` : `${m}:${rest}`;
}

/** The app's "shuffle" icon, taken from the player's button. */
function shuffleIcon() {
  return $("shuffle").querySelector("svg").cloneNode(true);
}

/** `symbol`: a character, or an icon (SVG node). */
function smallButton(label, symbol, onClick) {
  const button = el("button", "small");
  button.append(symbol);
  button.type = "button";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.addEventListener("click", onClick);
  return button;
}

/** List row: the main area calls `onOpen`, the buttons on the right do the rest. */
function row(item, sub, onOpen, actions = []) {
  const li = el("li", "track");
  const open = el("button", "open");
  open.type = "button";
  open.append(cover(item.cover));
  const meta = el("div", "meta");
  meta.append(el("div", "title", item.title), el("div", "sub", sub));
  open.append(meta);
  open.addEventListener("click", onOpen);
  li.append(open);
  if (actions.length) {
    const box = el("div", "actions");
    box.append(...actions);
    li.append(box);
  }
  return li;
}
