import { describe, expect, it, vi } from "vitest";
import { askPlatform, guessPlatform, isIpcNotReady } from "./platform.svelte";

describe("guessPlatform", () => {
  it("recognizes Android's WebView", () => {
    const s21 =
      "Mozilla/5.0 (Linux; Android 14; SM-G991B Build/UP1A.231005.007; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/157.0.8103.50 Mobile Safari/537.36";
    expect(guessPlatform(s21)).toBe("android");
  });

  it("recognizes macOS's WebKit", () => {
    const wkwebview =
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
    expect(guessPlatform(wkwebview)).toBe("macos");
  });

  it("falls back to desktop elsewhere", () => {
    const webview2 =
      "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
    const webkitgtk = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)";
    expect(guessPlatform(webview2)).toBe("desktop");
    expect(guessPlatform(webkitgtk)).toBe("desktop");
  });
});

describe("askPlatform", () => {
  const notReady = "Command platform not allowed by ACL";

  it("recognizes the rejection seen before IPC is ready", () => {
    expect(isIpcNotReady(notReady)).toBe(true);
    expect(isIpcNotReady(new Error("boom"))).toBe(false);
  });

  it("retries while IPC is not ready", async () => {
    const call = vi
      .fn()
      .mockRejectedValueOnce(notReady)
      .mockRejectedValueOnce(notReady)
      .mockResolvedValue("android");
    expect(await askPlatform(call, "desktop", 1000, 1)).toBe("android");
    expect(call).toHaveBeenCalledTimes(3);
  });

  it("falls back at once on another error", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const call = vi.fn().mockRejectedValue("boom");
    expect(await askPlatform(call, "android", 1000, 1)).toBe("android");
    expect(call).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });

  it("falls back once the budget is spent", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const call = vi.fn().mockRejectedValue(notReady);
    expect(await askPlatform(call, "android", 20, 5)).toBe("android");
    expect(call.mock.calls.length).toBeGreaterThan(1);
    warn.mockRestore();
  });
});
