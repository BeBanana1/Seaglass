// TIDAL Rewind (#129): the yearly mix and the link to the user's Rewind.

import { commands, type MediaItem } from "./ipc";
import { pushToast } from "./stores/toasts.svelte";

/** `mixType` of the year's mix ("2026"), the one Rewind is about. */
export const YEARLY_MIX = "HISTORY_YEARLY_MIX";

export const isYearlyMix = (item: MediaItem | undefined): boolean =>
  item?.kind === "mix" && item.mixType === YEARLY_MIX;

/** Opens the user's Rewind in the browser (personal link known to the backend). */
export async function openRewind(): Promise<void> {
  try {
    await commands.openRewind();
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}
