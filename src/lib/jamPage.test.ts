import { beforeEach, describe, expect, it } from "vitest";
import source from "../../src-tauri/src/jam/page/live.js?raw";

// The guests' page is made of classic scripts (`src-tauri/src/jam/page/`), served by the app and by
// the relay: `live.js` only declares functions, and is run here with what one of them needs.
type State = { now: { id: number } | null; skip?: { votes: number } };

/** `voted`: track the page voted for, as kept by the browser. */
function page(voted: number | null) {
  const kept = new Map<string, string>();
  if (voted) kept.set("seaglass-jam-skip", String(voted));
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
    votedFor: () => number | null;
  };
  return {
    kept,
    /** The host's state arrives: the track still voted for, if any. */
    receives(state: State) {
      forgetOldVote(state);
      return votedFor();
    },
  };
}

describe("vote to skip on the guests' page (#431)", () => {
  let guest: ReturnType<typeof page>;
  beforeEach(() => (guest = page(7)));

  it("holds while the host counts it", () => {
    expect(guest.receives({ now: { id: 7 }, skip: { votes: 1 } })).toBe(7);
    // Votes turned off for a moment, or nothing playing.
    expect(guest.receives({ now: { id: 7 } })).toBe(7);
    expect(guest.receives({ now: null })).toBe(7);
  });

  it("is over once another track plays", () => {
    expect(guest.receives({ now: { id: 8 }, skip: { votes: 0 } })).toBeNull();
    expect(guest.kept.size).toBe(0);
    expect(guest.receives({ now: { id: 7 }, skip: { votes: 0 } })).toBeNull();
  });

  it("is over when the track plays again, even if the page slept meanwhile", () => {
    expect(guest.receives({ now: { id: 7 }, skip: { votes: 0 } })).toBeNull();
  });
});
