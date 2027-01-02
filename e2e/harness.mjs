// What the smoke tests run against (#111): the fake TIDAL server, the WebView2 driver, and the
// `e2e` build of the app in its own data folders.
//
// The harness starts the app itself, with WebView2's DevTools on a fixed port, then attaches
// msedgedriver to it (`debuggerAddress`). Letting the driver launch the app (through
// tauri-driver) worked locally but never on GitHub's Windows runners: the page loaded, yet the driver
// never found the `DevToolsActivePort` file of the WebView2 it started.
import { spawn } from "node:child_process";
import { existsSync, rmSync } from "node:fs";
import { join } from "node:path";
import { remote } from "webdriverio";

import { dataDirs } from "./data-dirs.mjs";
import { edgeDriver } from "./driver.mjs";
import { startServer } from "./server.mjs";

const ROOT = join(import.meta.dirname, "..");
/** Identifier of `tauri.e2e.conf.json`: its folders are the test build's own. */
const IDENTIFIER = "dev.seaglass.e2e";
const DRIVER_PORT = 4444;
/**
 * WebView2's DevTools port of the app under test, set by `additionalBrowserArgs` in
 * `tauri.e2e.conf.json`: GitHub's runners ignore `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`.
 */
const DEVTOOLS_PORT = 9230;
export const APP =
  process.env.SEAGLASS_E2E_APP ?? join(ROOT, "src-tauri", "target", "debug", "seaglass.exe");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Waits for an HTTP answer on `url`, or for `gone()` to say the process ended. */
async function waitForHttp(url, timeoutMs, gone = () => null) {
  const until = Date.now() + timeoutMs;
  while (Date.now() < until) {
    const ended = gone();
    if (ended) throw new Error(ended);
    try {
      const resp = await fetch(url);
      if (resp.status < 500) return;
    } catch {
      // Not listening yet.
    }
    await sleep(200);
  }
  throw new Error(`no answer from ${url} after ${timeoutMs / 1000} s`);
}

/** Starts everything but the app, from empty data folders. */
export async function startHarness() {
  if (!existsSync(APP)) {
    throw new Error(`${APP} missing: run \`pnpm --dir e2e build\` first`);
  }
  for (const dir of dataDirs(IDENTIFIER)) rmSync(dir, { recursive: true, force: true });
  const server = await startServer();
  // `SEAGLASS_E2E_DRIVER_LOG=<file>`: verbose driver log, for a session that will not start.
  const log = process.env.SEAGLASS_E2E_DRIVER_LOG;
  let driver = null;
  try {
    driver = spawn(
      await edgeDriver(),
      [`--port=${DRIVER_PORT}`, ...(log ? ["--verbose", `--log-path=${log}`] : [])],
      { stdio: ["ignore", "inherit", "inherit"] },
    );
    await waitForHttp(`http://127.0.0.1:${DRIVER_PORT}/status`, 15_000);
  } catch (err) {
    // The caller has nothing to stop yet: a server left listening would keep Node running, a driver
    // would hold its port.
    driver?.kill();
    await server.close();
    throw err;
  }

  /** The running app's process, killed before the next launch and at the end. */
  let app = null;
  const quit = async () => {
    if (!app || app.exitCode !== null) return;
    const exited = new Promise((r) => app.once("exit", r));
    app.kill();
    await exited;
    // Its WebView2 processes end a moment later: the next app must not find the old DevTools
    // still listening on the port.
    const until = Date.now() + 15_000;
    while (Date.now() < until) {
      try {
        await fetch(`http://127.0.0.1:${DEVTOOLS_PORT}/json/version`);
        await sleep(200);
      } catch {
        return;
      }
    }
    throw new Error(`port ${DEVTOOLS_PORT} still answers after the app exited`);
  };

  return {
    server,
    /** Launches the app (a new process each time, same data folders) and attaches to it. */
    async launch(env = {}) {
      await quit();
      app = spawn(APP, [], {
        env: {
          ...process.env,
          SEAGLASS_E2E_SERVER: server.url,
          // None unless the test gives some: not the terminal's own.
          SEAGLASS_E2E_HIGHLIGHTS: "",
          ...env,
        },
        stdio: ["ignore", "inherit", "inherit"],
      });
      const started = app;
      await waitForHttp(`http://127.0.0.1:${DEVTOOLS_PORT}/json/version`, 30_000, () =>
        started.exitCode === null ? null : `the app exited (code ${started.exitCode})`,
      );
      return remote({
        hostname: "127.0.0.1",
        port: DRIVER_PORT,
        logLevel: "warn",
        capabilities: {
          browserName: "webview2",
          // Classic WebDriver: logs and the rest of the suite use it.
          "wdio:enforceWebDriverClassic": true,
          "ms:edgeOptions": { debuggerAddress: `127.0.0.1:${DEVTOOLS_PORT}` },
        },
      });
    },
    async stop() {
      await quit();
      driver.kill();
      await server.close();
    },
  };
}
