// What's new in the demo app (`pnpm demo:app --whats-new`, #515): the highlights waiting in
// `changes/highlights/`, as the next version will show them; without any for this platform, those of
// the last version that has some. Same choice as the preview without Tauri
// (`src/lib/mock/whatsNew.ts`).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dirname, "..", "..");
/** Above every version: closing the dialog marks the app's own as seen, so the next start shows
 *  these again. */
const VERSION = "999.0.0";
/** This computer, as `platforms` names it (`Target` in `whats_new.rs`). */
const PLATFORM = { win32: "windows", darwin: "macos" }[process.platform] ?? process.platform;

const read = (file) => JSON.parse(readFileSync(file, "utf8"));

/** Text of a `highlights.json`, for `SEAGLASS_E2E_HIGHLIGHTS` (`src-tauri/src/e2e/mod.rs`). */
export function demoHighlights(root = ROOT, platform = PLATFORM) {
  // Gone between two releases, when nothing waits there.
  const dir = join(root, "changes", "highlights");
  const names = existsSync(dir) ? readdirSync(dir).filter((name) => name.endsWith(".json")) : [];
  const pending = names.sort().map((name) => read(join(dir, name)));
  const released = read(join(root, "src-tauri", "highlights.json")).map((r) => r.highlights);
  // The app leaves out those of the other platforms: with nothing else, no dialog would open.
  const shownHere = ({ platforms }) =>
    !platforms || platforms.includes("desktop") || platforms.includes(platform);
  const highlights = [pending, ...released].find((batch) => batch.some(shownHere));
  if (!highlights) {
    throw new Error(
      `no highlight to show on ${platform} in changes/highlights/ or src-tauri/highlights.json`,
    );
  }
  return JSON.stringify([{ version: VERSION, highlights }]);
}
