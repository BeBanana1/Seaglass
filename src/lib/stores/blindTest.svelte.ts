// Blind test (gitea#434): mirror of the game held by the backend (`blind-test`), and the list
// chosen for the next game. No game logic here.

import { commands, events, type BlindTestView, type TrackId } from "../ipc";

/** List to draw the rounds from, chosen from a page's header. */
export interface BlindPool {
  title: string;
  trackIds: TrackId[];
}

export const blindTest = $state<{ view: BlindTestView | null; pool: BlindPool | null }>({
  view: null,
  pool: null,
});

/** Tracks needed to offer a game (four choices per round). */
export const BLIND_MIN_TRACKS = 4;

const ROUND_OPTIONS = [5, 10, 20];

/** Round counts to choose from for a list of `tracks` tracks; the first one stands for all of a
 *  shorter list. */
export const roundChoices = (tracks: number): number[] =>
  ROUND_OPTIONS.filter((n, i) => i === 0 || n <= tracks);

/** The choice closest to `rounds`, which another list or the last game may have left (#460). */
export const roundChoice = (rounds: number, tracks: number): number =>
  roundChoices(tracks)
    .filter((n, i) => i === 0 || n <= rounds)
    .at(-1) ?? ROUND_OPTIONS[0];

export async function initBlindTest() {
  await events.onBlindTest((view) => (blindTest.view = view));
  blindTest.view = await commands.blindTestState();
}
