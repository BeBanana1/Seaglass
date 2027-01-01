// Signal path in the player bar on desktop (#512): the full chain, or the chip with the format alone.
// Decided once, in `PlayerBar`, which only mounts that one.

import type { BarSignalPath, Theme } from "./ipc";
import { familyOf } from "./themes";

/** Choices offered in Settings › Appearance. */
export const BAR_SIGNAL_PATHS: BarSignalPath[] = ["theme", "detailed", "compact"];

/** The media query of a window with the room for the full chain: narrower, it would take it from the
 *  title and the progress bar, and the chip shows instead. Studio has neither margins nor a frame
 *  around its bar (#443); the other themes need more to leave as much to the title.
 *  `null`: the chip at any width, so there is no window size to follow. */
export function detailedRoom(choice: BarSignalPath, theme: Theme): string | null {
  const studio = familyOf(theme) === "studio";
  const wanted = choice === "theme" ? studio : choice === "detailed";
  if (!wanted) return null;
  return studio ? "(min-width: 1181px)" : "(min-width: 1280px)";
}
