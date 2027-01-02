// What's new in the demo app (`pnpm demo:app --whats-new`, #515): the highlights waiting in
// `changes/highlights/`, as the next version will show them; without any, those of the last one.
// Same choice as the preview without Tauri (`src/lib/mock/whatsNew.ts`).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dirname, "..", "..");
/** Above every version: closing the dialog marks the app's own as seen, so the next start shows
 *  these again. */
const VERSION = "999.0.0";

const read = (file) => JSON.parse(readFileSync(file, "utf8"));

/** Text of a `highlights.json`, for `SEAGLASS_E2E_HIGHLIGHTS` (`src-tauri/src/e2e/mod.rs`). */
export function demoHighlights(root = ROOT) {
  // Gone between two releases, when nothing waits there.
  const dir = join(root, "changes", "highlights");
  const names = existsSync(dir) ? readdirSync(dir).filter((name) => name.endsWith(".json")) : [];
  const pending = names.sort().map((name) => read(join(dir, name)));
  const [last] = read(join(root, "src-tauri", "highlights.json"));
  const highlights = pending.length > 0 ? pending : last?.highlights;
  if (!highlights) {
    throw new Error(
      "no highlight to show: changes/highlights/ and src-tauri/highlights.json are empty",
    );
  }
  return JSON.stringify([{ version: VERSION, highlights }]);
}
