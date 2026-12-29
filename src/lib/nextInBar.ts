// The next track shown in the player bar (#444): which one, if any.

import type { PlayerState, QueueView, Track } from "./ipc";

export interface NextInBar {
  track: Track;
  /** Suggested during a shuffle (#379), not chosen by the user. */
  suggested: boolean;
}

/** The manual queue first, then the rest of the context, as "Up next" does. Nothing while a track
 *  repeats (the next one is not what plays next) nor during a blind test (it would give the answer
 *  away). */
export function nextInBar(
  queue: Pick<QueueView, "manual" | "upcoming" | "suggestedNext">,
  repeat: PlayerState["repeat"],
  blindTest: boolean,
): NextInBar | null {
  if (repeat === "one" || blindTest) return null;
  if (queue.manual.length > 0) return { track: queue.manual[0], suggested: false };
  if (queue.upcoming.length === 0) return null;
  return { track: queue.upcoming[0], suggested: queue.suggestedNext };
}
