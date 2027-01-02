// End-to-end smoke tests (#111): the real app (Rust backend, IPC, ACL, CSP, WebView2) against
// the fake TIDAL server and the fake engine. A handful of paths a user takes on every launch,
// not a UI test suite: `docs/release.md`, "End-to-end tests".
//
//   pnpm --dir e2e build    (the `e2e` build of the app)
//   pnpm --dir e2e test
import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { startHarness } from "./harness.mjs";

let harness;
/** WebdriverIO session of the running app. */
let app;
/** Console errors of every session, read before it closes. */
const consoleErrors = [];

before(async () => {
  harness = await startHarness();
  app = await harness.launch();
});

after(async () => {
  await app?.deleteSession().catch(() => {});
  await harness?.stop();
});

const until = (check, message, timeout = 10_000) =>
  app.waitUntil(check, { timeout, timeoutMsg: message });

const texts = async (selector) => {
  const all = [];
  for (const el of await app.$$(selector)) all.push(await el.getText());
  return all;
};

/** Title shown in the player bar, `""` when nothing is loaded. */
const nowPlaying = async () => {
  const title = await app.$("footer .now .title");
  return (await title.isExisting()) ? title.getText() : "";
};

/** Position slider of the player bar, in seconds. */
const position = async () => Number(await app.$("footer .center input[type=range]").getValue());

/** Transport buttons: shuffle, previous, play, next, repeat. */
const transport = async (i) => (await app.$$("footer .center button"))[i];

const row = async (title) => {
  const rows = await app.$$("main .row");
  for (const r of rows) {
    if ((await r.$(".title").getText()).startsWith(title)) return r;
  }
  throw new Error(`no row "${title}"`);
};

async function collectConsoleErrors() {
  const logs = await app.getLogs("browser");
  consoleErrors.push(...logs.filter((l) => l.level === "SEVERE").map((l) => l.message));
}

test("starts signed in on home, with the catalog", async () => {
  const hero = await app.$("main .hero");
  await hero.waitForDisplayed({ timeout: 20_000 });
  await until(
    async () => (await hero.getText()).includes("Low Tide Sessions"),
    "home without the fixture album",
  );
});

test("a setting changes from the Settings page", async () => {
  await app.keys(["Control", ","]);
  // Second tab, Display: by its place, its name is still in the language of the machine.
  const display = await app.$('.settings [role="tab"]:nth-child(2)');
  await display.waitForClickable();
  await display.click();
  const english = await app.$('.settings [role="radio"][lang="en"]');
  await english.waitForClickable();
  await english.click();
  await until(async () => (await texts("nav button"))[0] === "Home", "language not applied");
  assert.equal(await english.getAttribute("aria-checked"), "true");
});

test("a search from the header returns results", async () => {
  await (await app.$("header .search-hint")).click();
  const palette = await app.$(".palette-input");
  await palette.waitForDisplayed();
  await palette.setValue("tide");
  // The results push the last row down: click once they are there.
  await until(
    async () => (await texts(".palette-list .palette-section")).length > 0,
    "no result in the palette",
  );
  await (await app.$(".palette-row.all")).click();
  const input = await app.$('main input[type="search"]');
  await input.waitForDisplayed();
  assert.equal(await input.getValue(), "tide");
  await until(
    async () => (await texts("main .row .title")).some((t) => t.startsWith("Sea Glass")),
    "no track in the search results",
  );
});

test("playing a track fills the player bar and the position moves", async () => {
  // On the title: in a narrow window (CI), the middle of the row is the album link.
  await (await row("Sea Glass")).$(".title").doubleClick();
  await until(async () => (await nowPlaying()) === "Sea Glass", "player bar not updated");
  await until(async () => (await position()) > 0.5, "position does not move");
});

test("next, previous and seek", async () => {
  await (await transport(3)).click();
  await until(async () => (await nowPlaying()) === "Undertow", "next did not advance");
  await (await transport(1)).click();
  await until(async () => (await nowPlaying()) === "Sea Glass", "previous did not go back");
  // Click at three quarters of the position slider: 2 min tracks (fake engine).
  const slider = await app.$("footer .center input[type=range]");
  const { width } = await slider.getSize();
  await slider.click({ x: Math.round(width / 4) });
  await until(async () => (await position()) > 60, "seek not applied");
});

test('"Add to queue" shows the track in the queue', async () => {
  const brine = await row("Brine");
  await brine.moveTo();
  const [, addToQueue] = await brine.$$(".queue-action");
  await addToQueue.click();
  await (await app.$('footer button[title="Queue"]')).click();
  await until(
    async () => (await texts(".queue-manual .queue-item")).some((t) => t.includes("Brine")),
    "track missing from the queue",
  );
});

test("the setting and the queue survive a restart", async () => {
  // The queue is saved after 2 s (`docs/player.md`, persistence).
  await new Promise((r) => setTimeout(r, 3_000));
  await collectConsoleErrors();
  await app.deleteSession();
  app = await harness.launch();
  await (await app.$("nav")).waitForDisplayed({ timeout: 20_000 });
  await until(async () => (await texts("nav button"))[0] === "Home", "language lost");
  await until(async () => (await nowPlaying()) === "Sea Glass", "queue not restored");
});

test("without a network, opens on the saved home and gets its session back (#310)", async () => {
  const showsAlbum = async () => {
    const hero = await app.$("main .hero");
    return (await hero.isExisting()) && (await hero.getText()).includes("Low Tide Sessions");
  };
  // Read in full by this launch, so saved for the next one.
  await until(showsAlbum, "home not loaded");
  await collectConsoleErrors();
  await app.deleteSession();
  let notice;
  harness.server.network.down = true;
  try {
    app = await harness.launch();
    await until(showsAlbum, "saved home not shown", 20_000);
    notice = await app.$("main .offline");
    await notice.waitForDisplayed();
  } finally {
    // A failure here must not take the next tests with it.
    harness.server.network.down = false;
  }
  // First retry after 5 s.
  await notice.waitForExist({ reverse: true, timeout: 20_000 });
  assert.equal(await showsAlbum(), true);
  const session = await app.execute(() => window.__TAURI_INTERNALS__.invoke("auth_status"));
  assert.equal(session.userId, 4242);
});

test("a track TIDAL refuses stops the one playing before it", async () => {
  // Through the commands: no row of the fixtures is unplayable (#289).
  const invoke = (cmd, args = {}) =>
    app.execute((c, a) => window.__TAURI_INTERNALS__.invoke(c, a), cmd, args);
  const play = (id) =>
    invoke("play_tracks", { trackIds: [id], startIndex: 0, shuffle: false, source: null });
  // What "Add to queue" left would follow the refused track.
  await invoke("clear_queue");
  await play(8001);
  await until(async () => {
    const s = await invoke("player_state");
    return !s.paused && !s.idle && s.timePos > 0.2;
  }, "the first track does not play");
  await play(8999);
  await until(async () => {
    const s = await invoke("player_state");
    return s.paused && s.idle && !s.loading;
  }, "the engine still plays after the refused track");

  // Same with the automatic radio, which that track does not have either: not the "End" card of a
  // queue that was heard.
  const settings = await invoke("playback_settings");
  await invoke("set_playback_settings", { settings: { ...settings, autoRadio: true } });
  await play(8999);
  await until(async () => {
    const s = await invoke("player_state");
    return s.paused && s.idle && !s.loading;
  }, "the player does not pause without a radio");
  // The radio's answer could still come after the pause.
  await new Promise((r) => setTimeout(r, 500));
  assert.equal((await invoke("player_state")).ended, false);
  await invoke("set_playback_settings", { settings });
});

test("an exported listening history comes back once, and clearing it asks first (#346)", async () => {
  const dir = mkdtempSync(join(tmpdir(), "seaglass-e2e-"));
  try {
    const device = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
    const album = { id: 7100, title: "Kept Album", artists: [], explicit: false, hires: false };
    const plays = [1_790_000_000_000, 1_790_000_300_000].map((playedAt, i) => ({
      device,
      trackId: 7101 + i,
      albumId: album.id,
      playedAt,
      duration: 200,
    }));
    const file = join(dir, "listening-history.json");
    writeFileSync(file, JSON.stringify({ format: 1, plays, albums: [album] }));

    await app.keys(["Control", ","]);
    const tab = await app.$("main").$("button=Data");
    await tab.waitForClickable();
    await tab.click();
    const input = await app.$('main input[type="file"]');
    await input.waitForExist();
    const imports = async (answer) => {
      // Not `setValue`, which first clears the field: impossible on a hidden one.
      await input.addValue(file);
      await until(
        async () => (await app.$("body").getText()).includes(answer),
        `import without "${answer}"`,
      );
    };
    await imports("2 plays added");
    await imports("No play to add, 2 already here");
    const kept = async () => {
      const history = await app.execute(() => window.__TAURI_INTERNALS__.invoke("play_history"));
      return history.recent.some((a) => a.title === "Kept Album");
    };
    assert.ok(await kept());

    // Clearing asks first, with the focus on "Cancel": Enter twice clears nothing.
    const clear = async () => (await app.$("main").$("button=Clear")).click();
    await clear();
    await app.$("main .confirm").waitForDisplayed();
    await until(
      () => app.execute(() => document.activeElement?.textContent.trim() === "Cancel"),
      "focus not on Cancel",
    );
    await app.keys(["Enter"]);
    await app.$("main .confirm").waitForExist({ reverse: true });
    assert.ok(await kept());
    await clear();
    await app.$("main .update-check.danger").click();
    await until(async () => !(await kept()), "history not cleared");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("what's new opens by itself, until it is closed (#515)", async () => {
  await collectConsoleErrors();
  await app.deleteSession();
  const text = (title) => ({ title, text: "Drag an album onto the sidebar." });
  const highlights = [{ icon: "pin", en: text("Pins"), fr: text("Épingles") }];
  app = await harness.launch({
    SEAGLASS_E2E_HIGHLIGHTS: JSON.stringify([{ version: "999.0.0", highlights }]),
  });
  const dialog = await app.$(".whats-new");
  await dialog.waitForDisplayed({ timeout: 20_000 });
  assert.equal(await dialog.$("h4").getText(), "Pins");
  await app.keys(["Escape"]);
  await dialog.waitForExist({ reverse: true });
});

test("no console error and no unknown TIDAL route", async () => {
  await collectConsoleErrors();
  assert.deepEqual(consoleErrors, []);
  assert.deepEqual(harness.server.unknown, []);
});
