// Theme catalog for the Appearance page (gitea#390): light / dark mode, families (light and dark
// variants of the same theme), icon family (#181), gallery order and filters. Pure logic,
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
  { id: "seaglass", scheme: "dark", family: "seaglass", icons: "regular" },
  { id: "studio-light", scheme: "light", family: "studio", icons: "light" },
  { id: "studio", scheme: "dark", family: "studio", icons: "light" },
  { id: "atelier", scheme: "light", family: "atelier", icons: "light" },
  { id: "atelier-dark", scheme: "dark", family: "atelier", icons: "light" },
  { id: "acidwave", scheme: "dark", family: "acidwave", icons: "bold" },
  { id: "surreal", scheme: "light", family: "surreal", icons: "regular" },
  { id: "solarpunk", scheme: "light", family: "solarpunk", icons: "regular" },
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
  { id: "artdeco", scheme: "dark", family: "artdeco", icons: "light" },
  { id: "cassette", scheme: "dark", family: "cassette", icons: "bold" },
  { id: "seance", scheme: "dark", family: "seance", icons: "light" },
  { id: "onboard-light", scheme: "light", family: "onboard", icons: "bold" },
  { id: "onboard", scheme: "dark", family: "onboard", icons: "bold" },
  { id: "noir", scheme: "dark", family: "noir", icons: "light" },
  { id: "hotel", scheme: "light", family: "hotel", icons: "light" },
  { id: "hotel-dark", scheme: "dark", family: "hotel", icons: "light" },
  { id: "desert", scheme: "light", family: "desert", icons: "light" },
  { id: "generique", scheme: "dark", family: "generique", icons: "bold" },
];

/** What a chosen accent color must be read on as text, in each theme (#520): taken from its tokens in
 *  `app.css`, a wallpaper or a cover included when text goes over it. */
const ACCENT_ON: Record<Theme, AccentBackgrounds> = {
  seaglass: { page: "#1f3d43", row: "#1b2e2d", art: "#616656" },
  "studio-light": { page: "#dadae0", row: "#f5f5f7" },
  studio: { page: "#1d1d21", row: "#0f0f11", art: "#636353" },
  atelier: { page: "#e6dfd0", row: "#f8f5ee" },
  "atelier-dark": { page: "#312c26", row: "#211e1a" },
  acidwave: { page: "#131315", row: "#070709" },
  surreal: { page: "#c1b8bd", row: "#e8dfd7" },
  solarpunk: { page: "#cfcab2", row: "#f3f2e2" },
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
  artdeco: { page: "#1e2227", row: "#0e1727" },
  cassette: { page: "#423325", row: "#34251a" },
  seance: { page: "#2b2424", row: "#1a1214" },
  "onboard-light": { page: "#d6d2c2", row: "#f0ede1" },
  onboard: { page: "#29271f", row: "#151612" },
  noir: { page: "#2a2a2a", row: "#171717" },
  hotel: { page: "#e3c8cd", row: "#fbf1ef" },
  "hotel-dark": { page: "#48272e", row: "#3b1820" },
  desert: { page: "#e4d7c0", row: "#f2e6cf", art: "#c69864" },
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

export type GalleryFilter = "all" | "favorites" | "light" | "dark";

export const GALLERY_FILTERS: GalleryFilter[] = ["all", "favorites", "light", "dark"];

/** Families shown by the gallery: filtered, favorites first, otherwise in catalog order.
 *  A family that has both variants appears in both mode filters. */
export function galleryFamilies(filter: GalleryFilter, favorites: Theme[]): Theme[] {
  const families = [...new Set(THEME_INFO.map((t) => t.family))];
  const isFavorite = (f: Theme) => favorites.includes(f);
  const shown = families.filter((f) => {
    if (filter === "favorites") return isFavorite(f);
    if (filter === "light" || filter === "dark")
      return variants(f).some((v) => v.scheme === filter);
    return true;
  });
  // Stable sort: the catalog order is kept within each group.
  return [...shown.filter(isFavorite), ...shown.filter((f) => !isFavorite(f))];
}

/** Theme applied by a click on a family's thumbnail: the current theme if it belongs to it,
 *  otherwise the variant of the mode filter, otherwise the one with the same mode as the
 *  current theme, otherwise the first one. */
export function variantFor(family: Theme, current: Theme, filter: GalleryFilter): Theme {
  const list = variants(family);
  if (list.some((v) => v.id === current)) return current;
  const scheme = filter === "light" || filter === "dark" ? filter : themeInfo(current).scheme;
  return (list.find((v) => v.scheme === scheme) ?? list[0] ?? themeInfo(family)).id;
}

/** Adds or removes a family from the favorites, without changing the order of the others. */
export function toggleFavorite(favorites: Theme[], family: Theme): Theme[] {
  return favorites.includes(family)
    ? favorites.filter((f) => f !== family)
    : [...favorites, family];
}
