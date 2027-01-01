// Signal path in the player bar on desktop (#512): the full chain, or the chip with the format alone.
// Decided once, in `PlayerBar`, which only mounts that one.

import type { BarSignalPath, Theme } from "./ipc";

/** Choices offered in Settings › Appearance. */
export const BAR_SIGNAL_PATHS: BarSignalPath[] = ["theme", "detailed", "compact"];

/** Window width from which the bar has room for the full chain: narrower, it would take it from the
 *  title and the progress bar. Studio has neither margins nor a frame around its bar (#443); the
 *  other themes need more to leave as much to the title. */
const ROOM = { studio: 1181, others: 1280 };

/** Whether the bar shows the full chain, in a window `width` wide. */
export function detailedInBar(choice: BarSignalPath, theme: Theme, width: number): boolean {
  if (width < (theme === "studio" ? ROOM.studio : ROOM.others)) return false;
  return choice === "theme" ? theme === "studio" : choice === "detailed";
}
