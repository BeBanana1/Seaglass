import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

/** Loading spinners: short-lived, smooth rotation kept on purpose. */
const SMOOTH_ALLOWED = /\bspin 0\.8s linear infinite/;

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name);
    if (e.isDirectory()) return sources(path);
    return /\.(svelte|css)$/.test(e.name) ? [path] : [];
  });
}

describe("looping animations (#120)", () => {
  it("advance by steps, about 10 per second, never on every frame", () => {
    // A smooth infinite animation makes the WebView draw on every frame (144 Hz here): ~38 % of
    // a core on desktop for a single glow. With `steps(n)`, Chromium only draws at each step.
    const offenders: string[] = [];
    for (const file of sources("src")) {
      readFileSync(file, "utf8")
        .split("\n")
        .forEach((line, i) => {
          // A duration then `infinite`: an animation shorthand, also alone on a line of a list.
          if (!/\b[\d.]+m?s\b[^;]*\binfinite\b/.test(line)) return;
          if (/steps\(\d+\)/.test(line) || SMOOTH_ALLOWED.test(line)) return;
          offenders.push(`${file}:${i + 1}: ${line.trim()}`);
        });
    }
    expect(offenders).toEqual([]);
  });
});
