// Background of "Now playing" (#530): which choices change something in a theme, and which one shows.

import type { NowPlayingBackground, Theme } from "./ipc";
import { familyOf } from "./themes";

/** Families whose own background there is the blurred cover (`Backdrop.svelte`). */
const COVER: Theme[] = ["seaglass", "studio"];
/** Families without a drawing: their own background is already plain. */
const PLAIN: Theme[] = ["atelier", "neumorph", "terminal", "midnight"];

/** Choices offered in Settings › Themes: none that would look like the theme's own. */
export function backgroundsOf(theme: Theme): NowPlayingBackground[] {
  const family = familyOf(theme);
  if (COVER.includes(family)) return ["theme", "plain"];
  if (PLAIN.includes(family)) return ["theme", "cover"];
  return ["theme", "cover", "plain"];
}

/** What shows: a choice made for every theme can be one that this theme does not offer. */
export function backgroundShown(choice: NowPlayingBackground, theme: Theme): NowPlayingBackground {
  return backgroundsOf(theme).includes(choice) ? choice : "theme";
}
