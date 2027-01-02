import { describe, expect, it } from "vitest";

/** Every component and theme source, as text (Vite, no Node types needed). */
const sources = import.meta.glob<string>("/src/**/*.{svelte,css}", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Play button and sliders, as the themes name them. */
const THEMED =
  /\.transport \.play\b|\.(?:progress|volume)[\w.:-]* \.(?:track|fill|cached)\b|\.(?:progress|volume)\b[^,]*slider-thumb/;
/** The same parts in the components that hold them, where the class of the component goes unsaid. */
const SCOPED = /\.(?:play|track|fill|cached)\b|slider-thumb/;
const HOLDERS = ["Transport", "Progress", "Volume"].map((n) => `/src/components/${n}.svelte`);

/** `text` cut at the commas that are not inside parentheses. */
function alternatives(text: string): string[] {
  const parts = [""];
  let depth = 0;
  for (const c of text) {
    if (c === "(") depth++;
    if (c === ")") depth--;
    if (c === "," && depth === 0) parts.push("");
    else parts[parts.length - 1] += c;
  }
  // Prettier breaks a long selector inside its parentheses.
  return parts.map((p) =>
    p
      .replace(/\s+/g, " ")
      .replace(/\( | \)/g, (c) => c.trim())
      .trim(),
  );
}

/** Selectors of a theme that reach one of these parts whatever style is chosen. */
function unguarded(css: string, part: RegExp): string[] {
  const rules = css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{/g);
  return [...rules].flatMap(([, selectors]) =>
    alternatives(selectors).filter((selector) => {
      if (!selector.includes("[data-theme=") || !part.test(selector)) return false;
      if (/\[data-theme="\w+"\](?:\[[^\]]+\])*:where\(:not\(\[data-controls\]\)\)/.test(selector))
        return false;
      // A rule shared with other buttons: the guard is on the part itself.
      const list = /:is\((.*)\)/.exec(selector)?.[1];
      return !list || alternatives(list).some((a) => part.test(a) && !a.includes("[data-controls"));
    }),
  );
}

describe("play button and sliders of the themes (#527)", () => {
  it("sees a rule that forgets the styles chosen in the settings", () => {
    const play = ':root[data-theme="noir"] .transport .play { color: red }';
    expect(unguarded(play, THEMED)).toHaveLength(1);
    const bars = ':root[data-theme="noir"] :is(.progress .fill, .volume .fill) { color: red }';
    expect(unguarded(bars, THEMED)).toHaveLength(1);
    expect(unguarded(':root[data-theme="noir"] .progress .time { color: red }', THEMED)).toEqual(
      [],
    );
  });

  it("only apply when no other style is chosen", () => {
    const themes = Object.entries(sources).filter(([file]) => file.startsWith("/src/themes/"));
    expect(themes.length).toBeGreaterThan(15);
    const found = [
      ...themes.flatMap(([file, css]) => unguarded(css, THEMED).map((s) => `${file}: ${s}`)),
      ...HOLDERS.flatMap((file) => {
        const style = /<style>([\s\S]*)<\/style>/.exec(sources[file])?.[1] ?? "";
        expect(style).toContain("[data-controls]");
        return unguarded(style, SCOPED).map((s) => `${file}: ${s}`);
      }),
    ];
    expect(found).toEqual([]);
  });

  it("use the tokens of every theme in the other styles", () => {
    const names = (end: string) =>
      [...sources["/src/controls.css"].matchAll(/var\((--[\w-]+)([,)])/g)]
        .filter((m) => m[2] === end)
        .map((m) => m[1]);
    expect([...new Set(names(")"))].sort()).toEqual([
      "--accent",
      "--accent-contrast",
      "--accent-text",
      "--text",
      "--track-cached",
      "--track-rest",
    ]);
    // Set by one theme: always with one of the above to fall back on.
    expect([...new Set(names(","))].sort()).toEqual([
      "--control-accent",
      "--control-accent-contrast",
    ]);
  });
});
