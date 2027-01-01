// Theme catalog for the Appearance page (gitea#390): light / dark mode, families (light and dark
// variants of the same theme), icon family (#181), gallery order and filters. Pure logic,
// without state: the presentation stays in the UI, the backend only knows the identifiers.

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

const byId = new Map(THEME_INFO.map((t) => [t.id, t]));

export function themeInfo(id: Theme): ThemeInfo {
  return byId.get(id) ?? { id, scheme: "dark", family: id, icons: "regular" };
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
