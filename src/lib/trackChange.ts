// A change of track the user asked for in the app (#113): the commands that start one (`ipc.ts`:
// Next, Previous, a track picked in a list or the queue) mark it here, and
// `trackAnnounce.svelte.ts` announces the next track to screen readers only then. No import, so
// that `ipc.ts` can use it without a cycle.

import type { TrackId } from "./bindings/TrackId";

/** How long after the command the new track still counts as asked for (the stream loads). */
export const EXPECT_MS = 8000;

let expectedUntil = 0;

export function expectTrackChange(now = Date.now()) {
  expectedUntil = now + EXPECT_MS;
}

/** Pure logic, tested. Never during a blind test: the announcement would give the answer away. */
export function shouldAnnounce(
  previous: TrackId | null,
  next: TrackId | null,
  now: number,
  until: number,
  blindTest: boolean,
): boolean {
  return !blindTest && next !== null && next !== previous && now <= until;
}

/** True once for a change of track asked for less than `EXPECT_MS` ago. */
export function takeTrackChange(
  previous: TrackId | null,
  next: TrackId | null,
  blindTest: boolean,
  now = Date.now(),
): boolean {
  if (!shouldAnnounce(previous, next, now, expectedUntil, blindTest)) return false;
  expectedUntil = 0;
  return true;
}
