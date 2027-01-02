// Accent color chosen by the user (gitea#23): what the themes need besides the color itself. Pure
// color logic, set on <html> by `stores/ui.svelte.ts`. Colors are `#rrggbb`, checked by the backend.

/** Backgrounds a theme puts behind text in the accent color, `#rrggbb`: of those that carry some,
 *  the one where it is the hardest to read (the darkest of a light theme, the lightest of a dark one). */
export interface AccentBackgrounds {
  /** As it is: the page, its header, a hovered button. */
  page: string;
  /** Panel under the track rows, which the current one tints with the accent. */
  row: string;
  /** Drawing or blurred cover under some buttons ("Now playing", header): icons only, never text. */
  art?: string;
}

/** Colors offered for the accent, besides the free picker: the same eight hues, in the same order,
 *  bright on a dark theme and deep on a light one (#513). On paper the bright ones left the Play
 *  button and the switches at 1.0:1 to 2.5:1; the deep ones are at 3:1 at least in every light theme. */
export const ACCENT_PRESETS = {
  dark: ["#c8ff00", "#3ddc97", "#4cc9f0", "#7c9cff", "#b388ff", "#ff5c8a", "#ff7a45", "#ffb547"],
  light: ["#4f6b00", "#0a7049", "#00688f", "#3a53c9", "#6d3fc4", "#b81d55", "#a83a0c", "#845200"],
};

/** WCAG AA for text. Icons share the color of the text next to them, so they have it too. */
export const TEXT_CONTRAST = 4.5;
/** WCAG AA for an icon, where no text goes (`AccentBackgrounds.art`). */
export const ICON_CONTRAST = 3;

/** Share of the accent in the background of the current track's row, hovered (`TrackRow.svelte`). A
 *  selected row takes more of it, and moves its texts closer to `--text` by itself. */
export const ROW_TINT = 0.18;

/** Red, green and blue from 0 to 1, as written in the color (sRGB, not linear). */
type Rgb = [number, number, number];

const parse = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as Rgb;
const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const fromLinear = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);

function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map(toLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** `color-mix(in srgb, over share, transparent)` laid on `under`. */
const tint = (under: Rgb, over: Rgb, share: number) =>
  under.map((c, i) => c * (1 - share) + over[i] * share) as Rgb;

/** WCAG contrast of two colors, 1 to 21. */
export function contrast(a: string, b: string): number {
  const [low, high] = [luminance(parse(a)), luminance(parse(b))].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
}

/** Text on the accent (Play button…): black on a light color, otherwise white. */
export function contrastOn(accent: string): string {
  // Threshold where the contrast with black and with white are equal.
  return luminance(parse(accent)) > 0.179 ? "#0a0a0b" : "#ffffff";
}

/**
 * The accent as a text color (#520): itself when it can be read on the theme's backgrounds,
 * otherwise darkened (light theme) or lightened (dark theme) only as far as 4.5:1 needs.
 */
export function accentText(accent: string, { page, row, art }: AccentBackgrounds): string {
  const color = parse(accent);
  const own = luminance(color);
  const light = luminance(parse(page)) > 0.179;
  // Luminance of the text that gives exactly `ratio` on `back`, then the one that suits them all.
  const limit = (back: Rgb, ratio: number) =>
    light ? (luminance(back) + 0.05) / ratio - 0.05 : (luminance(back) + 0.05) * ratio - 0.05;
  const limits = [parse(page), parse(row), tint(parse(row), color, ROW_TINT)].map((back) =>
    limit(back, TEXT_CONTRAST),
  );
  if (art) limits.push(limit(parse(art), ICON_CONTRAST));
  // Within what a color can give: on a background too far from the others, black or white at most.
  const wanted = Math.min(1, Math.max(0, light ? Math.min(...limits) : Math.max(...limits)));
  if (light ? own <= wanted : own >= wanted) return accent;

  // In linear light, the luminance follows the mix: no search, and a darkened color keeps its hue.
  const mixed = color.map(toLinear).map(
    (c) =>
      light
        ? (c * wanted) / own // with black
        : c + ((1 - c) * (wanted - own)) / (1 - own), // with white
  );
  // Rounded away from the background, never back under the contrast.
  const round = light ? Math.floor : Math.ceil;
  const channel = (c: number) => Math.min(255, Math.max(0, round(fromLinear(c) * 255)));
  return `#${mixed.map((c) => channel(c).toString(16).padStart(2, "0")).join("")}`;
}

/** Tokens that an accent replaces in the theme. Names: `app.css`. */
export const ACCENT_TOKENS = [
  "--accent",
  "--accent-strong",
  "--accent-contrast",
  "--accent-text",
  "--accent-text-strong",
] as const;

/** Value of each token for a chosen accent. */
export function accentTokens(
  accent: string,
  backgrounds: AccentBackgrounds,
): Record<(typeof ACCENT_TOKENS)[number], string> {
  const text = accentText(accent, backgrounds);
  // Hover variants: mixed with the text color (lighter on a dark background, darker on a light one).
  const strong = (color: string) => `color-mix(in oklab, ${color} 75%, var(--text))`;
  return {
    "--accent": accent,
    "--accent-strong": strong(accent),
    "--accent-contrast": contrastOn(accent),
    "--accent-text": text,
    "--accent-text-strong": strong(text),
  };
}
