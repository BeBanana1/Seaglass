import { beforeEach, describe, expect, it } from "vitest";
import source from "../../src-tauri/src/jam/page/live.js?raw";

// The guests' page is made of classic scripts (`src-tauri/src/jam/page/`), served by the app and by
// the relay: `live.js` only declares functions, and is run here with what one of them needs.
type State = { now: { id: number } | null; skip?: { votes: number; play?: number } };

/** `voted`: what the page voted for, as kept by the browser. */
function page(voted: string) {
  const kept = new Map([["seaglass-jam-skip", voted]]);
  const sessionStorage = {
    getItem: (key: string) => kept.get(key) ?? null,
    removeItem: (key: string) => kept.delete(key),
  };
  const make = new Function(
    "sessionStorage",
    `${source}\nreturn { forgetOldVote, votedFor: () => skipVotedFor };`,
  );
  const { forgetOldVote, votedFor } = make(sessionStorage) as {
    forgetOldVote: (state: State) => void;
    votedFor: () => string | null;
  };
  return {
    kept,
    /** The host's state arrives: is the vote still there? */
    holds(state: State) {
      forgetOldVote(state);
      return votedFor() !== null;
    },
  };
}

describe("vote to skip on the guests' page (#431)", () => {
  it("holds for the play it was made for", () => {
    const guest = page("7:41");
    expect(guest.holds({ now: { id: 7 }, skip: { votes: 1, play: 41 } })).toBe(true);
    // Sent before the vote was counted, arrived after.
    expect(guest.holds({ now: { id: 7 }, skip: { votes: 0, play: 41 } })).toBe(true);
    // Votes turned off for a moment, or nothing playing.
    expect(guest.holds({ now: { id: 7 } })).toBe(true);
    expect(guest.holds({ now: null })).toBe(true);
  });

  it("is over once another track plays", () => {
    const guest = page("7:41");
    expect(guest.holds({ now: { id: 8 }, skip: { votes: 0, play: 52 } })).toBe(false);
    expect(guest.kept.size).toBe(0);
  });

  it("is over when the track plays again, even if the page slept and others voted", () => {
    expect(page("7:41").holds({ now: { id: 7 }, skip: { votes: 2, play: 63 } })).toBe(false);
  });

  it("with a host up to 0.7.0, is over once another track is seen", () => {
    const guest = page("7:");
    expect(guest.holds({ now: { id: 7 }, skip: { votes: 1 } })).toBe(true);
    expect(guest.holds({ now: { id: 8 }, skip: { votes: 0 } })).toBe(false);
    expect(guest.holds({ now: { id: 7 }, skip: { votes: 0 } })).toBe(false);
  });
});
