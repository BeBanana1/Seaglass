import type { PlayerState, ShuffleMode } from "./ipc";

type Shuffle = Pick<PlayerState, "shuffle" | "shuffleSuggestions">;

/** The shuffle comes with suggestions right now (#390). */
export const suggesting = (s: Shuffle): boolean => s.shuffle && s.shuffleSuggestions === true;

/** Next position of the shuffle button: off, on, then with suggestions, except on a mix or a radio
 *  which take none (#394). */
export function nextShuffle(s: Shuffle): ShuffleMode {
  if (!s.shuffle) return "on";
  return s.shuffleSuggestions === false ? "suggestions" : "off";
}

/** Tracks of the list between two suggestions: as `SuggestionInterval` on the Rust side. */
export const MIN_SUGGESTION_INTERVAL = 1;
export const MAX_SUGGESTION_INTERVAL = 50;
