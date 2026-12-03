// The app's `e2e` build (#111): debug, no installer, frontend built by Tauri's
// `beforeBuildCommand`, separate identifier (`tauri.e2e.conf.json`). Output:
// `src-tauri/target/debug/seaglass.exe`, where the harness looks for it.
import { execSync } from "node:child_process";
import { join } from "node:path";

execSync("pnpm tauri build --debug --no-bundle --features e2e --config e2e/tauri.e2e.conf.json", {
  cwd: join(import.meta.dirname, ".."),
  stdio: "inherit",
});
