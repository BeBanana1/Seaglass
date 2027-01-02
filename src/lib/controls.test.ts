import { describe, expect, it } from "vitest";

/** Every component and theme source, as text (Vite, no Node types needed). */
const sources = import.meta.glob<string>("/src/**/*.{svelte,css}", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Play button (that of the mini player too) and sliders, as the themes name them. */
const THEMED =
  /\.(?:transport|controls)\b.* \.play\b|\.(?:progress|volume)\b.*(?: \.(?:track|fill|cached)\b|slider-thumb)/;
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

/** `selector` with each of its `:is()` replaced by what it holds, one at a time. */
function expanded(selector: string): string[] {
  const start = selector.indexOf(":is(");
  if (start < 0) return [selector];
  let end = start + 4;
  for (let depth = 1; depth > 0 && end < selector.length; end++) {
    if (selector[end] === "(") depth++;
    if (selector[end] === ")") depth--;
  }
  return alternatives(selector.slice(start + 4, end - 1)).flatMap((one) =>
    expanded(selector.slice(0, start) + one + selector.slice(end)),
  );
}

/** On the theme, or on the part itself in a rule shared with other buttons. */
const GUARD = /:where\((?::root)?:not\(\[data-controls\]\)(?: \*)?\)/;

/** Selectors of a theme that reach one of these parts whatever style is chosen. */
function unguarded(css: string, part: RegExp): string[] {
  const rules = css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{/g);
  return [...rules]
    .flatMap(([, selectors]) => alternatives(selectors).flatMap(expanded))
    .filter((s) => s.includes("[data-theme=") && part.test(s) && !GUARD.test(s));
}

/** Rules that lay the color of what goes on the accent on `--text` instead. */
const mismatched = (css: string) =>
  [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .filter(
      ([, , body]) =>
        /(?:^|[\s;])color:\s*var\(--accent-contrast\)/.test(body) &&
        /(?:^|[\s;])background(?:-color)?:\s*var\(--text\)/.test(body),
    )
    .map(([, selector]) => selector.trim());

describe("color of the icon on a button (#565)", () => {
  it("sees the color made for the accent on the color of the text", () => {
    const rule = (color: string, background: string) =>
      `.play { color: var(${color}); background: var(${background}); }`;
    expect(mismatched(rule("--accent-contrast", "--text"))).toEqual([".play"]);
    expect(mismatched(rule("--accent-contrast", "--accent"))).toEqual([]);
    expect(mismatched(rule("--bg", "--text"))).toEqual([]);
  });

  it("goes with its background everywhere", () => {
    expect(
      Object.entries(sources).flatMap(([file, css]) => mismatched(css).map((s) => `${file}: ${s}`)),
    ).toEqual([]);
  });
});

describe("play button and sliders of the themes (#527)", () => {
  const forgotten = (rule: string) =>
    unguarded(`:root[data-theme="noir"]${rule} { color: red }`, THEMED).length;

  it("sees a rule that forgets the styles chosen in the settings", () => {
    expect(forgotten(" .transport .play")).toBe(1);
    expect(forgotten(" .mini .controls .play:hover")).toBe(1);
    expect(forgotten(" .volume input::-webkit-slider-thumb")).toBe(1);
    expect(forgotten(" :is(.progress .fill, .volume .fill)")).toBe(2);
    expect(forgotten(" :is(.progress, .volume) .track")).toBe(2);
    expect(forgotten(" :is(.a, .b:is(.c, .d)) .transport .play")).toBe(3);
  });

  it("leaves alone the rules that have it, and the other parts", () => {
    const guard = ":where(:not([data-controls]))";
    expect(forgotten(`${guard} :is(.progress, .volume) .track`)).toBe(0);
    expect(forgotten(" :is(.transport .play:where(:root:not([data-controls]) *), .close)")).toBe(0);
    // Said of another button, it does not count for this one.
    expect(forgotten(" :is(.close:where(:root:not([data-controls]) *), .transport .play)")).toBe(1);
    expect(forgotten(" .progress .time")).toBe(0);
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
