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
    // Guard against Vitest stubbing `.css?raw` imports to empty strings.
    expect(sources["/src/app.css"]?.length).toBeGreaterThan(0);
    expect(sources["/src/themes/seance.css"]?.length).toBeGreaterThan(0);
    expect(offenders).toEqual([]);
  });
});

/** Rules that run or freeze a loop with the playback. */
const PLAYBACK_RULE = /\[data-playing="true"\]/;
/** Loops that follow something else: the caret of Terminal, always there, the bars of the current
 *  track (`.paused`) and the clip of a blind test round (`.spinning`). */
const WITHOUT_PLAYBACK = [
  "/src/components/NowBars.svelte",
  "/src/themes/terminal.css",
  "/src/views/blindTest/BlindTestRound.svelte",
];

describe("looping decorations while paused (#539)", () => {
  it("each file with one also ties it to the playback", () => {
    const missing: string[] = [];
    for (const [file, text] of Object.entries(sources)) {
      if (WITHOUT_PLAYBACK.includes(file)) continue;
      const blocks = text.match(/[^{}]*\{[^}]*\binfinite\b[^}]*\}/g) ?? [];
      const loops = blocks.filter(
        (block) =>
          /\b[\d.]+m?s\b[^;]*\binfinite\b/.test(block) &&
          !SMOOTH_ALLOWED.test(block) &&
          !SPINNER_ONLY.test(block),
      );
      if (loops.length > 0 && !PLAYBACK_RULE.test(text)) missing.push(file);
    }
    expect(missing).toEqual([]);
  });
});

/**
 * Looping decorations that need no rule of their own on Android: what the background draws
 * (its wrapper cuts every animation there, `docs/android.md`) and the theme's loading spinner
 * (short-lived, like the default one).
 */
const ANDROID_EXEMPT = [/\/components\/backdrops\//, /\/components\/Ambient\.svelte$/];
const SPINNER_ONLY = /\.spinner(?:::(?:before|after))?\s*\{[^}]*\binfinite\b/;

/** An Android-only block that stops or freezes an animation. */
const ANDROID_STOP =
  /(?<!:not\()\[data-platform="android"\][^{]*\{[^}]*animation(?:-play-state)?\s*:\s*(?:none|paused)/;

describe("looping animations on Android (#277)", () => {
  it("each file with one also stops it on Android", () => {
    const missing: string[] = [];
    for (const [file, text] of Object.entries(sources)) {
      if (ANDROID_EXEMPT.some((re) => re.test(file))) continue;
      const loops = text
        .split("\n")
        .filter((line) => /\b[\d.]+m?s\b[^;]*\binfinite\b/.test(line))
        .filter((line) => !SMOOTH_ALLOWED.test(line));
      if (loops.length === 0) continue;
      // Every loop of the file is the theme's spinner: nothing to stop.
      const blocks = text.match(/[^{}]*\{[^}]*\binfinite\b[^}]*\}/g) ?? [];
      if (blocks.length > 0 && blocks.every((block) => SPINNER_ONLY.test(block))) continue;
      if (!ANDROID_STOP.test(text)) missing.push(file);
    }
    expect(missing).toEqual([]);
  });
});
