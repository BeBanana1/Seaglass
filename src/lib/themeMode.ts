// Light, dark or the device's mode (#513): which theme shows. Pure logic, without state.

import type { Theme, ThemeMode, UiSettings } from "./ipc";
import { familyOf, themeInfo, variantIn, variants, type Scheme } from "./themes";

/** Choices offered in Settings › Themes. */
export const THEME_MODES: ThemeMode[] = ["light", "dark", "system"];

type Chosen = Pick<UiSettings, "theme" | "themeMode">;

/** The mode in use; never chosen, that of the theme. */
export function modeOf({ theme, themeMode }: Chosen): ThemeMode {
  return themeMode ?? themeInfo(theme).scheme;
}

export function schemeIn(mode: ThemeMode, systemDark: boolean): Scheme {
  if (mode !== "system") return mode;
  return systemDark ? "dark" : "light";
}

/** The theme that shows: the variant of the mode, or the theme as it is when it has no other. */
export function themeInMode(chosen: Chosen, systemDark: boolean): Theme {
  return variantIn(familyOf(chosen.theme), schemeIn(modeOf(chosen), systemDark));
}

/** The mode that goes with a theme just picked: the one in use, unless the theme has a variant for it
 *  and is the other one ("Theme: light Studio" in the palette, with the dark mode). */
export function modeWith(theme: Theme, mode: ThemeMode, systemDark: boolean): ThemeMode {
  const { scheme, family } = themeInfo(theme);
  const paired = variants(family).length > 1;
  return paired && schemeIn(mode, systemDark) !== scheme ? scheme : mode;
}
