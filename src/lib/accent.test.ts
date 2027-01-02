import { describe, expect, it } from "vitest";
import {
  ACCENT_PRESETS,
  accentText,
  accentTokens,
  contrast,
  contrastOn,
  coverAccent,
  ICON_CONTRAST,
  ROW_TINT,
  TEXT_CONTRAST,
} from "./accent";
import { accentBackgrounds, THEME_INFO } from "./themes";

/** Every component, view and theme source, as text (Vite, no Node types needed). */
const sources = import.meta.glob<string>("/src/**/*.{svelte,css}", {
  query: "?raw",
  import: "default",
  eager: true,
});

const PRESETS = [...ACCENT_PRESETS.light, ...ACCENT_PRESETS.dark];

/** What the free picker can give, besides the colors offered. */
const PICKED = ["#000000", "#ffffff", "#808080", "#0000ff", "#00ff00", "#ffff00", "#1a0033"];

/** Background of the current row, hovered: `color-mix(in srgb, accent 18%, transparent)` on the panel. */
function currentRow(row: string, accent: string): string {
  const channel = (i: number) => {
    const [under, over] = [row, accent].map((c) => parseInt(c.slice(i, i + 2), 16));
    return Math.round(under * (1 - ROW_TINT) + over * ROW_TINT);
  };
  return `#${[1, 3, 5].map((i) => channel(i).toString(16).padStart(2, "0")).join("")}`;
}

const PAPER = { page: "#f3efe6", row: "#f8f5ee" };
const NIGHT = { page: "#101010", row: "#181818" };

describe("contrast", () => {
  it("follows WCAG", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrast("#ffffff", "#000000")).toBeCloseTo(21, 5);
    expect(contrast("#777777", "#ffffff")).toBeCloseTo(4.48, 2);
  });

  it("puts black or white on the accent, whichever is read best", () => {
    expect(contrastOn("#c8ff00")).toBe("#0a0a0b");
    expect(contrastOn("#1f3a6b")).toBe("#ffffff");
    for (const accent of [...PRESETS, ...PICKED]) {
      expect(contrast(accent, contrastOn(accent)), accent).toBeGreaterThanOrEqual(4.4);
    }
  });
});

describe("colors offered (#513)", () => {
  it("are the same hues for light and dark themes", () => {
    const hue = (hex: string) => {
      const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
      return (Math.atan2(Math.sqrt(3) * (g - b), 2 * r - g - b) * 180) / Math.PI;
    };
    expect(ACCENT_PRESETS.light).toHaveLength(ACCENT_PRESETS.dark.length);
    ACCENT_PRESETS.light.forEach((color, i) => {
      const apart = Math.abs(hue(color) - hue(ACCENT_PRESETS.dark[i])) % 360;
      expect(Math.min(apart, 360 - apart), color).toBeLessThan(25);
    });
  });

  it("can be seen filled on the page and the panels of their themes", () => {
    for (const { id, scheme } of THEME_INFO) {
      const { page, row } = accentBackgrounds(id);
      for (const color of ACCENT_PRESETS[scheme]) {
        for (const back of [page, row]) {
          // Dark Alloy, lit metal: its page takes the accent as text, not as a fill.
          const wanted = id === "alloy-dark" && back === page ? 2.5 : ICON_CONTRAST;
          expect(contrast(color, back), `${color} in ${id}`).toBeGreaterThanOrEqual(wanted);
        }
      }
    }
  });
});

describe("accent as text (#520)", () => {
  for (const { id, scheme } of THEME_INFO) {
    const accentOn = accentBackgrounds(id);
    it(`can be read in ${id}`, () => {
      for (const accent of [...PRESETS, ...PICKED]) {
        const text = accentText(accent, accentOn);
        expect(text).toMatch(/^#[0-9a-f]{6}$/);
        for (const back of [accentOn.page, accentOn.row, currentRow(accentOn.row, accent)]) {
          // A background rounded to 8 bits: the last hundredth is not the color's.
          expect(contrast(text, back), `${accent} on ${back}`).toBeGreaterThan(
            TEXT_CONTRAST - 0.02,
          );
        }
        if (!accentOn.art) continue;
        const icon = contrast(text, accentOn.art);
        expect(icon, `${accent} on the drawing`).toBeGreaterThanOrEqual(ICON_CONTRAST);
      }
    });

    it(`has backgrounds of its scheme in ${id}`, () => {
      for (const back of [accentOn.page, accentOn.row]) {
        expect(back).toMatch(/^#[0-9a-f]{6}$/);
        expect(contrastOn(back)).toBe(scheme === "light" ? "#0a0a0b" : "#ffffff");
      }
    });
  }

  it("is the accent itself when it can already be read", () => {
    expect(accentText("#1f3a6b", PAPER)).toBe("#1f3a6b");
    expect(accentText("#c8ff00", NIGHT)).toBe("#c8ff00");
    expect(accentText("#000000", PAPER)).toBe("#000000");
    expect(accentText("#ffffff", NIGHT)).toBe("#ffffff");
  });

  it("changes no more than the contrast needs", () => {
    for (const accent of PRESETS) {
      for (const on of [PAPER, NIGHT]) {
        const text = accentText(accent, on);
        if (text === accent) continue;
        const backs = [on.page, on.row, currentRow(on.row, accent)];
        expect(Math.min(...backs.map((b) => contrast(text, b)))).toBeLessThan(TEXT_CONTRAST + 0.15);
      }
    }
  });

  it("goes further for an icon on a drawing", () => {
    const art = "#c69864";
    const text = accentText("#c8ff00", { ...PAPER, art });
    expect(contrast(accentText("#c8ff00", PAPER), art)).toBeLessThan(ICON_CONTRAST);
    expect(contrast(text, art)).toBeGreaterThanOrEqual(ICON_CONTRAST);
    expect(contrast(text, art)).toBeLessThan(ICON_CONTRAST + 0.1);
  });

  it("stops at black and white when no color can be read", () => {
    const light = { page: "#d0d0d0", row: "#303030" };
    const dark = { page: "#202020", row: "#909090" };
    for (const accent of [...PRESETS, ...PICKED]) {
      expect(accentText(accent, light), accent).toBe("#000000");
      expect(accentText(accent, dark), accent).toBe("#ffffff");
    }
  });

  it("darkens on paper and lightens at night, with the same hue", () => {
    const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    const [r, g, b] = channels(accentText("#c8ff00", PAPER));
    expect(g).toBeGreaterThan(r);
    expect(b).toBe(0);
    const pale = channels(accentText("#0000ff", NIGHT));
    expect(pale[2]).toBe(255);
    expect(pale[0]).toBe(pale[1]);
  });
});

describe("accent taken from the cover (#528)", () => {
  const COVERS = [
    ...PRESETS,
    "#0000ff",
    "#00ff00",
    "#ffff00",
    "#1a0033",
    "#101a40",
    "#f6d8c0",
    "#428181",
  ];

  for (const { id } of THEME_INFO) {
    it(`can be seen filled and read in ${id}`, () => {
      const on = accentBackgrounds(id);
      for (const cover of COVERS) {
        const accent = coverAccent(cover, on)!;
        expect(accent, cover).toMatch(/^#[0-9a-f]{6}$/);
        for (const back of [on.page, on.row]) {
          expect(contrast(accent, back), `${cover} on ${back}`).toBeGreaterThanOrEqual(
            ICON_CONTRAST,
          );
          expect(contrast(accentText(accent, on), back)).toBeGreaterThan(TEXT_CONTRAST - 0.02);
        }
        expect(contrast(accent, contrastOn(accent)), cover).toBeGreaterThanOrEqual(TEXT_CONTRAST);
      }
    });
  }

  it("is the color of the cover when it can already be seen", () => {
    expect(coverAccent("#1f3a6b", PAPER)).toBe("#1f3a6b");
    expect(coverAccent("#c8ff00", NIGHT)).toBe("#c8ff00");
  });

  it("keeps a color next to those on which no text can be read", () => {
    // Luminance just past 0.189 on paper, just under 0.183 at night: 4.5:1 already.
    for (const [cover, on] of [
      ["#438383", PAPER],
      ["#428080", NIGHT],
    ] as const) {
      expect(contrast(cover, contrastOn(cover)), cover).toBeGreaterThanOrEqual(TEXT_CONTRAST);
      expect(contrast(cover, contrastOn(cover)), cover).toBeLessThan(TEXT_CONTRAST + 0.08);
      expect(coverAccent(cover, on)).toBe(cover);
    }
  });

  it("has nothing to take from a black, white or gray cover", () => {
    for (const gray of ["#000000", "#ffffff", "#808080", "#0a0a0c", "#f4f2ef", "#7d8288"]) {
      expect(coverAccent(gray, PAPER), gray).toBeNull();
      expect(coverAccent(gray, NIGHT), gray).toBeNull();
    }
  });

  it("stays a color once brightened or darkened", () => {
    const spread = (hex: string) => {
      const channels = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
      return Math.max(...channels) - Math.min(...channels);
    };
    expect(spread(coverAccent("#101a40", NIGHT)!)).toBeGreaterThan(100);
    expect(spread(coverAccent("#ffff00", PAPER)!)).toBeGreaterThan(100);
  });
});

describe("tokens of a chosen accent", () => {
  it("leave the color as it is on fills", () => {
    const tokens = accentTokens("#c8ff00", PAPER);
    expect(tokens["--accent"]).toBe("#c8ff00");
    expect(tokens["--accent-contrast"]).toBe("#0a0a0b");
    expect(tokens["--accent-strong"]).toContain("#c8ff00 75%");
    expect(tokens["--accent-text"]).toBe(accentText("#c8ff00", PAPER));
    expect(tokens["--accent-text-strong"]).toContain(`${tokens["--accent-text"]} 75%`);
  });

  it("default to the accent of the theme", () => {
    expect(sources["/src/app.css"]).toContain("--accent-text: var(--accent);");
    expect(sources["/src/app.css"]).toContain("--accent-text-strong: var(--accent-strong);");
  });

  it("are the ones the sources use for text", () => {
    expect(Object.keys(sources).length).toBeGreaterThan(50);
    // `color:` alone: not `background-color:`, `border-color:` or `accent-color:`.
    const raw = /(?<![\w-])color:\s*(?:color-mix\([^;]*)?var\(--accent(?:-strong)?\)/g;
    // The reverse of a filled badge: the two colors are made for each other.
    const reversed = "background: var(--accent-contrast)";
    const found = Object.entries(sources).flatMap(([file, text]) =>
      [...text.matchAll(raw)]
        .filter(({ index }) => {
          const rule = text.slice(text.lastIndexOf("{", index), text.indexOf("}", index));
          return !rule.includes(reversed);
        })
        .map(({ index, 0: rule }) => `${file}:${text.slice(0, index).split("\n").length}: ${rule}`),
    );
    expect(found).toEqual([]);
  });
});
