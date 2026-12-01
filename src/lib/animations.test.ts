import { describe, expect, it } from "vitest";

/** Every component, view and theme source, as text (Vite, no Node types needed). */
const sources = import.meta.glob<string>("/src/**/*.{svelte,css}", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Loading spinners: short-lived, smooth rotation kept on purpose. */
const SMOOTH_ALLOWED = /\bspin 0\.8s linear infinite/;

describe("looping animations (#120)", () => {
  it("advance by steps, about 10 per second, never on every frame", () => {
    // A smooth infinite animation makes the WebView draw on every frame (144 Hz here): ~38 % of
    // a core on desktop for a single glow. With `steps(n)`, Chromium only draws at each step.
    const offenders: string[] = [];
    for (const [file, text] of Object.entries(sources)) {
      text.split("\n").forEach((line, i) => {
        // A duration then `infinite`: an animation shorthand, also alone on a line of a list.
        if (!/\b[\d.]+m?s\b[^;]*\binfinite\b/.test(line)) return;
        if (/steps\(\d+\)/.test(line) || SMOOTH_ALLOWED.test(line)) return;
        offenders.push(`${file}:${i + 1}: ${line.trim()}`);
      });
    }
    expect(Object.keys(sources).length).toBeGreaterThan(50);
    expect(offenders).toEqual([]);
  });
});
