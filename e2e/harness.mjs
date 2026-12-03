// What the smoke tests run against (#111): the fake TIDAL server, tauri-driver with the
// WebView2 driver, and the `e2e` build of the app in its own data folders.
import { spawn } from "node:child_process";
import { existsSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { remote } from "webdriverio";

import { edgeDriver } from "./driver.mjs";
import { startServer } from "./server.mjs";

const ROOT = join(import.meta.dirname, "..");
/** Identifier of `tauri.e2e.conf.json`: its folders are the test build's own. */
const IDENTIFIER = "dev.seaglass.e2e";
const DRIVER_PORT = 4444;
export const APP =
  process.env.SEAGLASS_E2E_APP ?? join(ROOT, "src-tauri", "target", "debug", "seaglass.exe");

/** Data (SQLite) and WebView2 / log folders of the test build, never the installed app's. */
function dataDirs() {
  const roaming = process.env.APPDATA ?? join(homedir(), "AppData", "Roaming");
  const local = process.env.LOCALAPPDATA ?? join(homedir(), "AppData", "Local");
  return [join(roaming, IDENTIFIER), join(local, IDENTIFIER)];
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForPort(port, timeoutMs) {
  const until = Date.now() + timeoutMs;
  while (Date.now() < until) {
    try {
      const resp = await fetch(`http://127.0.0.1:${port}/status`);
      if (resp.ok || resp.status === 404) return;
    } catch {
      // Not listening yet.
    }
    await sleep(200);
  }
  throw new Error(`nothing listening on port ${port}`);
}

/**
 * With `SEAGLASS_E2E_DRIVER_LOG=<file>`, the WebView2 driver writes a verbose log there
 * (through a wrapper: tauri-driver passes it no option). For a session that will not start.
 */
function withLog(exe) {
  const log = process.env.SEAGLASS_E2E_DRIVER_LOG;
  if (!log) return exe;
  const wrapper = join(dirname(exe), "msedgedriver-verbose.cmd");
  writeFileSync(wrapper, `@"${exe}" %* --verbose "--log-path=${log}"\r\n`);
  return wrapper;
}

/** Starts everything but the app, from empty data folders. */
export async function startHarness() {
  if (!existsSync(APP)) {
    throw new Error(`${APP} missing: run \`pnpm --dir e2e build\` first`);
  }
  for (const dir of dataDirs()) rmSync(dir, { recursive: true, force: true });
  const server = await startServer();
  const nativeDriver = withLog(await edgeDriver());
  const driver = spawn(
    "tauri-driver",
    ["--port", String(DRIVER_PORT), "--native-driver", nativeDriver],
    {
      env: { ...process.env, SEAGLASS_E2E_SERVER: server.url },
      stdio: ["ignore", "inherit", "inherit"],
    },
  );
  await waitForPort(DRIVER_PORT, 15_000);
  return {
    server,
    /** Launches the app (a new process each time, same data folders). */
    launch: () =>
      remote({
        hostname: "127.0.0.1",
        port: DRIVER_PORT,
        logLevel: "warn",
        capabilities: {
          browserName: "wry",
          // Classic WebDriver only: tauri-driver does not proxy WebDriver BiDi's WebSocket.
          "wdio:enforceWebDriverClassic": true,
          "tauri:options": { application: APP },
        },
      }),
    async stop() {
      driver.kill();
      await server.close();
    },
  };
}
