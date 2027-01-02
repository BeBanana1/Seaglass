// What `pnpm demo:app --whats-new` gives the app.
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, test } from "node:test";

import { demoHighlights } from "./highlights.mjs";

let root;

const write = (path, value) => writeFileSync(join(root, path), JSON.stringify(value));
const released = (...names) =>
  write(
    "src-tauri/highlights.json",
    names.map((name) => ({ version: "0.1.0", highlights: [{ icon: name }] })),
  );
const waiting = (files) => {
  mkdirSync(join(root, "changes", "highlights"), { recursive: true });
  for (const [name, value] of Object.entries(files)) write(`changes/highlights/${name}`, value);
};
const shown = (platform = "windows") => JSON.parse(demoHighlights(root, platform));

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "seaglass-highlights-"));
  mkdirSync(join(root, "src-tauri"));
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

test("those waiting for the next version come first", () => {
  released("last");
  waiting({ "2-b.json": { icon: "b" }, "1-a.json": { icon: "a" } });
  assert.deepEqual(shown(), [{ version: "999.0.0", highlights: [{ icon: "a" }, { icon: "b" }] }]);
});

test("without any, those of the last version", () => {
  released("last", "older");
  assert.deepEqual(shown(), [{ version: "999.0.0", highlights: [{ icon: "last" }] }]);
});

test("those of the other platforms only give way to an older version", () => {
  waiting({ "1-a.json": { icon: "a", platforms: ["android"] } });
  write("src-tauri/highlights.json", [
    { version: "0.3.0", highlights: [{ icon: "mac", platforms: ["macos"] }] },
    { version: "0.2.0", highlights: [] },
    { version: "0.1.0", highlights: [{ icon: "computer", platforms: ["desktop"] }] },
  ]);
  assert.equal(shown("windows")[0].highlights[0].icon, "computer");
  assert.equal(shown("macos")[0].highlights[0].icon, "mac");
});

test("nothing at all is said rather than shown as an app without a dialog", () => {
  released();
  assert.throws(() => shown(), /no highlight to show/);
  waiting({ "1-a.json": { icon: "a", platforms: ["android"] } });
  assert.throws(() => shown(), /no highlight to show on windows/);
});
