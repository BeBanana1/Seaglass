// --- Connection -----------------------------------------------------------------

function updateAppLink() {
  const link = $("open-app");
  if (!link) return;
  const show = Boolean(code) && !$("remote").hidden && /Android/i.test(navigator.userAgent);
  link.hidden = !show;
  if (show) {
    link.href = `seaglass://link?host=${encodeURIComponent(location.host)}&code=${encodeURIComponent(code)}`;
  } else {
    link.removeAttribute("href");
  }
}

function showJoin(error) {
  closeEvents();
  dragging.position = false;
  dragging.volume = false;
  // Maybe another account when it connects again (#457).
  playlistsLoaded = false;
  $("playlists").replaceChildren();
  $("remote").hidden = true;
  $("join").hidden = false;
  updateAppLink();
  const err = $("join-error");
  err.hidden = !error;
  err.textContent = error || "";
  $("code").value = code;
  $("code").focus();
}

async function join(candidate) {
  code = candidate.replace(/[\s-]/g, "").toUpperCase();
  // The first call derives the code's key (PBKDF2, about a second on a phone).
  const button = $("connect");
  button.disabled = true;
  button.textContent = t.connecting;
  try {
    await api("join");
  } catch (e) {
    if (!lostAccess(e)) showJoin(message(e.kind));
    return;
  } finally {
    button.disabled = false;
    button.textContent = t.connect;
  }
  localStorage.setItem(CODE_KEY, code);
  keepKey();
  $("join").hidden = true;
  $("remote").hidden = false;
  updateAppLink();
  openEvents();
  if (!$("pane-playlists").hidden) loadPlaylists();
}

/** Bumped on every close: a stream asked for before it is not opened. */
let eventsRound = 0;
let eventsRetry = null;
const EVENTS_RETRY_MS = 3000;

/**
 * State stream with a single-use token, asked through a sealed call (#227): the code never
 * goes in the URL. On an error the page asks for a fresh token itself: the browser's own
 * reconnection would reuse the spent one, and each refusal counts against this address.
 */
async function openEvents() {
  closeEvents();
  const round = eventsRound;
  let token;
  try {
    ({ token } = await api("events/token"));
  } catch (e) {
    // A code changed from the computer is refused here.
    if (round === eventsRound && !lostAccess(e)) retryEvents();
    return;
  }
  if (round !== eventsRound || typeof token !== "string") return;
  events = new EventSource(`api/events?token=${encodeURIComponent(token)}`);
  events.onmessage = (event) => {
    try {
      render(JSON.parse(event.data));
    } catch {
      // Unreadable message: the next one will replace it.
    }
  };
  events.onerror = () => {
    closeEvents();
    retryEvents();
  };
}

function retryEvents() {
  clearTimeout(eventsRetry);
  eventsRetry = setTimeout(() => {
    if (code && !$("remote").hidden) openEvents();
  }, EVENTS_RETRY_MS);
}

function closeEvents() {
  eventsRound += 1;
  clearTimeout(eventsRetry);
  events?.close();
  events = null;
}

// --- Player -------------------------------------------------------------------

function position() {
  if (!state) return 0;
  const elapsed = state.paused || state.loading ? 0 : (performance.now() - receivedAt) / 1000;
  return Math.min(state.position + elapsed, state.duration || Infinity);
}

function tick() {
  if (!state || dragging.position) return;
  const pos = position();
  $("position").value = String(Math.floor(pos));
  $("elapsed").textContent = clock(pos);
}

function render(next) {
  state = next;
  receivedAt = performance.now();
  $("player").classList.toggle("loading", next.loading);

  const now = $("now");
  now.replaceChildren();
  if (next.now) {
    now.append(cover(next.now.cover));
    const meta = el("div", "meta");
    meta.append(
      el("div", "title", next.now.title),
      el("div", "sub", next.now.artists),
      el("div", "album", next.now.album),
    );
    now.append(meta);
  } else {
    now.append(el("div", "muted", t.nothing));
  }

  const seek = $("position");
  seek.max = String(next.duration || 0);
  seek.disabled = !next.now || !next.duration;
  $("total").textContent = clock(next.duration);
  tick();

  const play = $("play");
  play.textContent = next.paused ? "▶" : "❚❚";
  play.title = next.paused ? t.play : t.pause;
  play.setAttribute("aria-label", play.title);
  play.disabled = !next.now;
  $("previous").disabled = !next.now;
  $("next").disabled = !next.hasNext;

  const shuffle = $("shuffle");
  shuffle.classList.toggle("on", next.shuffle);
  shuffle.setAttribute("aria-pressed", String(next.shuffle));
  const repeat = $("repeat");
  repeat.classList.toggle("on", next.repeat !== "off");
  repeat.classList.toggle("one", next.repeat === "one");
  repeat.setAttribute("aria-pressed", String(next.repeat !== "off"));

  const mute = $("mute");
  mute.classList.toggle("silent", next.muted || next.volume === 0);
  mute.classList.toggle("on", next.muted);
  mute.setAttribute("aria-pressed", String(next.muted));
  if (!dragging.volume) {
    $("volume").value = String(next.volume);
    $("volume-value").textContent = String(next.volume);
  }

  renderQueue(next);
}

function renderQueue(next) {
  const manual = $("manual");
  manual.replaceChildren(
    ...next.manual.map((track, index) =>
      row(track, track.artists, () => send("jump", { part: "manual", index, trackId: track.id }), [
        smallButton(t.remove, "✕", () => send("remove", { trackId: track.id })),
      ]),
    ),
  );
  const upcoming = $("upcoming");
  upcoming.replaceChildren(
    ...next.upcoming.map((track, index) =>
      row(track, track.artists, () =>
        send("jump", { part: "upcoming", index, trackId: track.id }),
      ),
    ),
  );
  $("manual-title").hidden = !next.manual.length;
  $("upcoming-title").hidden = !next.upcoming.length;
  $("queue-empty").hidden = Boolean(next.manual.length || next.upcoming.length);
}

function setupPlayer() {
  $("play").addEventListener("click", () => {
    if (!state) return;
    // `render` dates the position from now: keep where the bar is, not the last push (#271).
    state.position = position();
    // Explicit, not a toggle: a double tap does not trigger the pause again.
    state.paused = !state.paused;
    send("pause", { paused: state.paused });
    render(state);
  });
  for (const [id, label] of [
    ["previous", t.previous],
    ["next", t.next],
    ["shuffle", t.shuffle],
    ["repeat", t.repeat],
    ["mute", t.mute],
  ]) {
    $(id).title = label;
    $(id).setAttribute("aria-label", label);
  }
  $("previous").addEventListener("click", () => send("previous"));
  $("next").addEventListener("click", () => send("next"));
  $("shuffle").addEventListener("click", () => state && send("shuffle", { enabled: !state.shuffle }));
  $("repeat").addEventListener("click", () => {
    if (!state) return;
    const mode = { off: "all", all: "one", one: "off" }[state.repeat] || "off";
    send("repeat", { mode });
  });
  $("mute").addEventListener("click", () => state && send("mute", { muted: !state.muted }));

  // Sliders: one command on release, not during the gesture.
  const seek = $("position");
  seek.addEventListener("input", () => {
    dragging.position = true;
    $("elapsed").textContent = clock(Number(seek.value));
  });
  seek.addEventListener("change", async () => {
    const seconds = Number(seek.value);
    if (state) {
      state.position = seconds;
      receivedAt = performance.now();
    }
    dragging.position = false;
    await send("seek", { seconds });
  });
  const volume = $("volume");
  volume.addEventListener("input", () => {
    dragging.volume = true;
    $("volume-value").textContent = volume.value;
  });
  volume.addEventListener("change", async () => {
    dragging.volume = false;
    await send("volume", { level: Number(volume.value) });
  });
  // Gesture cancelled (the browser takes the finger back to scroll): no `change`, yet the
  // sliders must follow the pushed state again (#271, like the Jam page).
  for (const event of ["pointercancel", "blur"]) {
    seek.addEventListener(event, () => {
      if (!dragging.position) return;
      dragging.position = false;
      tick();
    });
    volume.addEventListener(event, () => {
      if (!dragging.volume) return;
      dragging.volume = false;
      if (state) {
        volume.value = String(state.volume);
        $("volume-value").textContent = String(state.volume);
      }
    });
  }
  // Releasing back on the starting value emits no `change`: clear dragging after `change` runs.
  seek.addEventListener("pointerup", () => {
    setTimeout(() => {
      if (!dragging.position) return;
      dragging.position = false;
      tick();
    }, 0);
  });
  volume.addEventListener("pointerup", () => {
    setTimeout(() => {
      if (!dragging.volume) return;
      dragging.volume = false;
      if (state) {
        volume.value = String(state.volume);
        $("volume-value").textContent = String(state.volume);
      }
    }, 0);
  });
  setInterval(tick, 250);
}
