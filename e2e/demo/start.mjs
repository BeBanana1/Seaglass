// Demo app: the real app and its Rust backend, on the invented catalog of the website demo, without
// an account, mpv or a request to TIDAL (`docs/interface.md`, "Demo app").
//
//   pnpm demo:app              `tauri dev`: the interface reloads as it is edited, Rust is rebuilt
//   pnpm demo:app --build      a build with its own interface, under the app's CSP, then started
//   pnpm demo:app --fresh      from empty data folders (settings, queue, history), Windows only
//   pnpm demo:app --whats-new  opens "What's new" at every start, on the next version's highlights
import { spawn } from "node:child_process";
import { readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

import { dataDirs } from "../data-dirs.mjs";
import { printUnknown } from "../http.mjs";
import { demoHighlights } from "./highlights.mjs";
import { PORT, startDemoServer } from "./server.mjs";

const ROOT = join(import.meta.dirname, "..", "..");
const CONFIG = join(ROOT, "e2e", "tauri.demo.conf.json");
const TAURI = join(ROOT, "node_modules", "@tauri-apps", "cli", "tauri.js");
const TARGET = process.env.CARGO_TARGET_DIR ?? join(ROOT, "src-tauri", "target");
const APP = join(TARGET, "debug", process.platform === "win32" ? "seaglass.exe" : "seaglass");

/** Runs a program to its end in this terminal, and gives its exit code. */
const run = (program, args, env = {}) =>
  new Promise((resolve, reject) => {
    const child = spawn(program, args, {
      cwd: ROOT,
      stdio: "inherit",
      env: { ...process.env, ...env },
    });
    child.once("error", reject);
    child.once("exit", (code) => resolve(code ?? 1));
  });

const tauri = (command, args, env) =>
  run(process.execPath, [TAURI, command, "--features", "e2e", "--config", CONFIG, ...args], env);

async function main() {
  const { values } = parseArgs({
    options: {
      build: { type: "boolean" },
      fresh: { type: "boolean" },
      "whats-new": { type: "boolean" },
    },
  });
  if (values.fresh && process.platform !== "win32") {
    throw new Error("--fresh only knows the folders of Windows");
  }
  // Nothing to show stops here, before a build. Empty without the option: not the terminal's own.
  const highlights = values["whats-new"] ? demoHighlights() : "";
  // Before anything is touched: a demo app already running holds the port, and must keep its data and its program.
  const server = await startDemoServer().catch((e) => {
    if (e.code !== "EADDRINUSE") throw e;
    throw new Error(`port ${PORT} is taken: is the demo app already running?`);
  });

  // Ctrl+C reaches the build or the app too: this script ends after them.
  process.on("SIGINT", () => {});

  if (values.fresh) {
    const { identifier } = JSON.parse(readFileSync(CONFIG, "utf8"));
    for (const dir of dataDirs(identifier)) rmSync(dir, { recursive: true, force: true });
  }
  if (values.build) {
    const code = await tauri("build", ["--debug", "--no-bundle"]);
    if (code !== 0) return code;
  }

  console.log(`Fake TIDAL server on ${server.url}. Close the app, or Ctrl+C here, to stop.`);
  printUnknown(server);
  const env = { SEAGLASS_E2E_SERVER: server.url, SEAGLASS_E2E_HIGHLIGHTS: highlights };
  return values.build ? run(APP, [], env) : tauri("dev", [], env);
}

main().then(
  (code) => process.exit(code),
  (e) => {
    console.error(e.message);
    process.exit(1);
  },
);
