import { describe, expect, it } from "vitest";

/** Every component, view and theme source, as text (Vite, no Node types needed). */
const sources = import.meta.glob<string>("/src/**/*.{svelte,css}", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Calls of `name(...)` in `text`, whole, whatever they contain. */
function calls(text: string, name: string): { line: number; call: string }[] {
  const found = [];
  for (let at = text.indexOf(name); at >= 0; at = text.indexOf(name, at + 1)) {
    let end = at + name.length;
    for (let depth = 1; depth > 0 && end < text.length; end++) {
      if (text[end] === "(") depth++;
      if (text[end] === ")") depth--;
    }
    const call = text.slice(at, end).replace(/\s+/g, " ");
    found.push({ line: text.slice(0, at).split("\n").length, call });
  }
  return found;
}

/** Chroma of a `#rrggbb` color in oklch: 0 for a grey, 0.1 to 0.3 for a vivid color. */
function chroma(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return Math.hypot(
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  );
}

const offenders = (check: (text: string) => { line: number; call: string }[]) =>
  Object.entries(sources).flatMap(([file, text]) =>
    check(text).map(({ line, call }) => `${file}:${line}: ${call}`),
  );

// docs/themes.md, "Other engines".
describe("CSS that WebKit draws like Chromium (#371)", () => {
  it("reads the sources", () => {
    expect(Object.keys(sources).length).toBeGreaterThan(50);
    expect(sources["/src/app.css"]).toContain("--no-hue: none;");
    expect(chroma("#808080")).toBeLessThan(0.001);
    expect(chroma("#ff0000")).toBeCloseTo(0.258, 2);
  });

  it("mixes near-greys in oklch without their hue", () => {
    // Chromium ignores the hue of a color under a chroma of about 0.02, WebKit does not.
    const found = offenders((text) =>
      // Prettier may put `in oklch` on a line of its own; it may name how the hue turns.
      calls(text, "color-mix(").filter(
        ({ call }) =>
          /^color-mix\( ?in oklch\b/.test(call) &&
          (call.match(/#[0-9a-f]{6}\b/gi) ?? []).some((hex) => {
            const c = chroma(hex);
            return c > 0.001 && c < 0.025;
          }),
      ),
    );
    expect(found).toEqual([]);
  });

  it("writes a missing hue as var(--no-hue)", () => {
    expect(
      offenders((text) => calls(text, "oklch(").filter(({ call }) => /\bnone\b/.test(call))),
    ).toEqual([]);
  });

  it("repeats thin stripes with a tile, not with a long gradient", () => {
    const found = offenders((text) =>
      calls(text, "repeating-linear-gradient(").filter(({ call }) => {
        // No direction at all: `to bottom`. A slanted one is an angle, or two sides (`to top left`).
        const slanted = /\( ?(?:(?!(?:0|90|180|270)deg)-?[\d.]+(?:deg|turn|rad)|to \w+ \w+),/.test(
          call,
        );
        const lengths = [...call.matchAll(/([\d.]+)px/g)].map((m) => Number(m[1]));
        return !slanted && lengths.length > 0 && Math.max(...lengths) < 10;
      }),
    ).filter((o) => !o.startsWith("/src/components/ThemePreview.svelte")); // A few stripes only.
    expect(found).toEqual([]);
  });
});
