// App platform, read once at startup (decided on the Rust side). On Android, the UI
// switches to a touch layout and hides the desktop settings; on macOS, a desktop too, the keys
// and some strings change (`shortcuts.ts`, `i18n/mac.ts`). `data-platform` on `<html>` is used
// by the styles.

import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { commands, type Platform } from "./ipc";

export const platform = $state<{ name: Platform; mobile: boolean; mac: boolean }>({
  name: "desktop",
  mobile: false,
  mac: false,
});

/** Fallback without IPC: Android's WebView always announces "Android" in its user-agent, and
 *  the one of macOS "Macintosh". */
export function guessPlatform(userAgent: string): Platform {
  if (/\bAndroid\b/.test(userAgent)) return "android";
  return /\bMacintosh\b/.test(userAgent) ? "macos" : "desktop";
}

/** On Android, wry sends each IPC message with the URL it last saw in `onPageStarted`
 *  (`RustWebViewClient.currentUrl`), which is still `about:blank` while the UI thread
 *  has not run that callback. On a cold start the page's script can get there first:
 *  Tauri then sees a remote origin and rejects the command (#114, 2 cold starts out of
 *  20 on the S21). Once one command is accepted, the URL is set for the page's life. */
export function isIpcNotReady(error: unknown): boolean {
  return /not allowed by ACL/.test(String(error));
}

/** `platform` command, retried while IPC is not ready (see `isIpcNotReady`). It is the
 *  app's first IPC call and nothing else calls IPC before it resolves, so it also holds
 *  the mount until IPC accepts commands. The budget is in time, not in attempts: on a
 *  busy cold start a 50 ms timer fired after 660 ms. Any other error, or the budget
 *  spent, keeps the user-agent fallback rather than the desktop layout on a phone. */
export async function askPlatform(
  call: () => Promise<Platform>,
  fallback: Platform,
  budgetMs = 1500,
  stepMs = 50,
): Promise<Platform> {
  const deadline = performance.now() + budgetMs;
  for (;;) {
    try {
      return await call();
    } catch (e) {
      if (!isIpcNotReady(e) || performance.now() >= deadline) {
        console.warn("platform() failed, falling back to the user-agent:", e);
        return fallback;
      }
    }
    await new Promise((resolve) => setTimeout(resolve, stepMs));
  }
}

export async function initPlatform() {
  platform.name = await askPlatform(commands.platform, guessPlatform(navigator.userAgent));
  platform.mobile = platform.name === "android";
  platform.mac = platform.name === "macos";
  document.documentElement.dataset.platform = platform.name;
}

/** Desktop mini-player (gitea#384): the `mini` window loads the same page. The label is
 *  read from the WebView's metadata, without a round trip. Outside Tauri: `?mini`. */
export function isMiniWindow(): boolean {
  if ("__TAURI_INTERNALS__" in window) return getCurrentWebviewWindow().label === "mini";
  return import.meta.env.DEV && new URLSearchParams(location.search).has("mini");
}
