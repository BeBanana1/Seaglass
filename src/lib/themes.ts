// Theme catalog for Settings › Themes (gitea#390): light / dark mode, families (light and dark
// variants of the same theme), icon family (#181), gallery order and groups. Pure logic,
// without state: the presentation stays in the UI, the backend only knows the identifiers.

import type { AccentBackgrounds } from "./accent";
import type { IconFamily } from "./icons";
import type { Theme } from "./ipc";

export type Scheme = "light" | "dark";

export interface ThemeInfo {
  id: Theme;
  scheme: Scheme;
  /** Identifier of the family: that of its first theme, the one without `-light` or `-dark`. */
  family: Theme;
  /** Phosphor icon weight used by this theme (#181). */
  icons: IconFamily;
}

/** Themes in gallery order; names and descriptions in `i18n/settings/themes.ts`. */
export const THEME_INFO: ThemeInfo[] = [
  { id: "seaglass-light", scheme: "light", family: "seaglass", icons: "regular" },
  { id: "seaglass", scheme: "dark", family: "seaglass", icons: "regular" },
  { id: "studio-light", scheme: "light", family: "studio", icons: "light" },
  { id: "studio", scheme: "dark", family: "studio", icons: "light" },
  { id: "atelier", scheme: "light", family: "atelier", icons: "light" },
  { id: "atelier-dark", scheme: "dark", family: "atelier", icons: "light" },
  { id: "acidwave", scheme: "dark", family: "acidwave", icons: "bold" },
  { id: "surreal", scheme: "light", family: "surreal", icons: "regular" },
  { id: "surreal-dark", scheme: "dark", family: "surreal", icons: "regular" },
  { id: "solarpunk", scheme: "light", family: "solarpunk", icons: "regular" },
  { id: "solarpunk-dark", scheme: "dark", family: "solarpunk", icons: "regular" },
  { id: "cyberpunk", scheme: "dark", family: "cyberpunk", icons: "bold" },
  { id: "neumorph", scheme: "light", family: "neumorph", icons: "regular" },
  { id: "neumorph-dark", scheme: "dark", family: "neumorph", icons: "regular" },
  { id: "terminal-light", scheme: "light", family: "terminal", icons: "bold" },
  { id: "terminal", scheme: "dark", family: "terminal", icons: "bold" },
  { id: "riso", scheme: "light", family: "riso", icons: "bold" },
  { id: "riso-dark", scheme: "dark", family: "riso", icons: "bold" },
  { id: "bauhaus", scheme: "light", family: "bauhaus", icons: "bold" },
  { id: "bauhaus-dark", scheme: "dark", family: "bauhaus", icons: "bold" },
  { id: "aero", scheme: "light", family: "aero", icons: "regular" },
  { id: "aero-dark", scheme: "dark", family: "aero", icons: "regular" },
  { id: "alloy", scheme: "light", family: "alloy", icons: "bold" },
  { id: "alloy-dark", scheme: "dark", family: "alloy", icons: "bold" },
  { id: "midnight", scheme: "dark", family: "midnight", icons: "light" },
  { id: "estampe", scheme: "light", family: "estampe", icons: "light" },
  { id: "estampe-dark", scheme: "dark", family: "estampe", icons: "light" },
  { id: "artdeco-light", scheme: "light", family: "artdeco", icons: "light" },
  { id: "artdeco", scheme: "dark", family: "artdeco", icons: "light" },
  { id: "cassette-light", scheme: "light", family: "cassette", icons: "bold" },
  { id: "cassette", scheme: "dark", family: "cassette", icons: "bold" },
  { id: "seance", scheme: "dark", family: "seance", icons: "light" },
  { id: "onboard-light", scheme: "light", family: "onboard", icons: "bold" },
  { id: "onboard", scheme: "dark", family: "onboard", icons: "bold" },
  { id: "noir", scheme: "dark", family: "noir", icons: "light" },
  { id: "hotel", scheme: "light", family: "hotel", icons: "light" },
  { id: "hotel-dark", scheme: "dark", family: "hotel", icons: "light" },
  { id: "desert", scheme: "light", family: "desert", icons: "light" },
  { id: "desert-dark", scheme: "dark", family: "desert", icons: "light" },
  { id: "generique", scheme: "dark", family: "generique", icons: "bold" },
];

/** What a chosen accent color must be read on as text, in each theme (#520): taken from its tokens in
 *  `app.css`, a wallpaper or a cover included when text goes over it. */
const ACCENT_ON: Record<Theme, AccentBackgrounds> = {
  "seaglass-light": { page: "#bfcdcd", row: "#dfe8e8" },
  seaglass: { page: "#1f3d43", row: "#1b2e2d", art: "#616656" },
  "studio-light": { page: "#dadae0", row: "#f5f5f7" },
  studio: { page: "#1d1d21", row: "#0f0f11", art: "#636353" },
  atelier: { page: "#e6dfd0", row: "#f8f5ee" },
  "atelier-dark": { page: "#312c26", row: "#211e1a" },
  acidwave: { page: "#131315", row: "#070709" },
  surreal: { page: "#c1b8bd", row: "#e8dfd7" },
  "surreal-dark": { page: "#40355a", row: "#30284a" },
  solarpunk: { page: "#cfcab2", row: "#f3f2e2" },
  "solarpunk-dark": { page: "#2f4f39", row: "#1d3526" },
  cyberpunk: { page: "#071f2a", row: "#080a12" },
  neumorph: { page: "#d8d2d6", row: "#dfd6d9" },
  "neumorph-dark": { page: "#352d2f", row: "#352d2f" },
  "terminal-light": { page: "#f3f6ee", row: "#f3f6ee" },
  terminal: { page: "#040704", row: "#040704" },
  riso: { page: "#f4efe4", row: "#f9f7ef", art: "#94afc1" },
  "riso-dark": { page: "#2d2937", row: "#201c2b" },
  bauhaus: { page: "#e4e0d8", row: "#f7f3ea" },
  "bauhaus-dark": { page: "#32312f", row: "#1f1f1e" },
  aero: { page: "#ccdbde", row: "#e3f2f4" },
  "aero-dark": { page: "#33464f", row: "#1d2f38" },
  alloy: { page: "#c8cacd", row: "#dddee1" },
  "alloy-dark": { page: "#4c5555", row: "#2e3437", art: "#787575" },
  midnight: { page: "#171717", row: "#000000" },
  estampe: { page: "#e6e3da", row: "#f8f2e6", art: "#8e959b" },
  "estampe-dark": { page: "#273343", row: "#1c2738" },
  "artdeco-light": { page: "#d6caa9", row: "#f8f1df" },
  artdeco: { page: "#1e2227", row: "#0e1727" },
  "cassette-light": { page: "#d2b588", row: "#f2e7ce" },
  cassette: { page: "#423325", row: "#34251a" },
  seance: { page: "#2b2424", row: "#1a1214" },
  "onboard-light": { page: "#d6d2c2", row: "#f0ede1" },
  onboard: { page: "#29271f", row: "#151612" },
  noir: { page: "#2a2a2a", row: "#171717" },
  hotel: { page: "#e3c8cd", row: "#fbf1ef" },
  "hotel-dark": { page: "#48272e", row: "#3b1820" },
  desert: { page: "#e4d7c0", row: "#f2e6cf", art: "#c69864" },
  "desert-dark": { page: "#2f2c3a", row: "#232539" },
  generique: { page: "#343029", row: "#231f1b" },
};

const byId = new Map(THEME_INFO.map((t) => [t.id, t]));

export function themeInfo(id: Theme): ThemeInfo {
  return byId.get(id) ?? { id, scheme: "dark", family: id, icons: "regular" };
}

/** Backgrounds of the text in the accent color. */
export function accentBackgrounds(id: Theme): AccentBackgrounds {
  return ACCENT_ON[id] ?? ACCENT_ON.seaglass;
}

export function familyOf(id: Theme): Theme {
  return themeInfo(id).family;
}

export function iconFamilyOf(id: Theme): IconFamily {
  return themeInfo(id).icons;
}

/** Variants of a family, the light one first (order of `THEME_INFO`). */
export function variants(family: Theme): ThemeInfo[] {
  return THEME_INFO.filter((t) => t.family === family);
}

/** Theme of a family in a mode: its variant, or the only one it has. */
export function variantIn(family: Theme, scheme: Scheme): Theme {
  const list = variants(family);
  return (list.find((v) => v.scheme === scheme) ?? list[0] ?? themeInfo(family)).id;
}

/** Every family, in catalog order. */
export const FAMILIES: Theme[] = [...new Set(THEME_INFO.map((t) => t.family))];

export interface Gallery {
  /** One theme per family that has this mode. */
  matching: Theme[];
  /** The families that only exist in the other mode: shown apart rather than hidden (#513). */
  others: Theme[];
}

/** Gallery of a mode: every family once, favorites first, otherwise in catalog order. */
export function galleryOf(scheme: Scheme, favorites: Theme[], favoritesOnly = false): Gallery {
  const isFavorite = (f: Theme) => favorites.includes(f);
  const rest = favoritesOnly ? [] : FAMILIES.filter((f) => !isFavorite(f));
  const themes = [...FAMILIES.filter(isFavorite), ...rest].map((f) => variantIn(f, scheme));
  const matches = (id: Theme) => themeInfo(id).scheme === scheme;
  return { matching: themes.filter(matches), others: themes.filter((id) => !matches(id)) };
}

/** Adds or removes a family from the favorites, without changing the order of the others. */
export function toggleFavorite(favorites: Theme[], family: Theme): Theme[] {
  return favorites.includes(family)
    ? favorites.filter((f) => f !== family)
    : [...favorites, family];
}
