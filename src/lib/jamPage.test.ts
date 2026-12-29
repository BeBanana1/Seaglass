import { beforeEach, describe, expect, it } from "vitest";
import gameSource from "../../src-tauri/src/jam/page/game.js?raw";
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

type Game = {
  round: number;
  phase: "guess" | "revealed";
  mode: "choices";
  choices: { title: string }[];
  players: { id: number; answered: boolean }[];
};

/** Page of player 1, whose answers the host takes. `shown`: each time the round was drawn, the
 *  titles offered, or "sent" once answered. */
function gamePage() {
  const shown: string[] = [];
  const node = { hidden: false, textContent: "", replaceChildren: () => {} };
  const api = () => Promise.resolve({ player: 1 });
  const t = { game: "", gameRound: () => "" };
  const storage = { setItem: () => {} };
  // The last declaration of a function wins: what draws is replaced.
  const make = new Function(
    "location, localStorage, $, t, api, shown",
    `let code = "", name = "", lastState = null;
    function render(state) { lastState = state; renderGame(state); }
    ${gameSource}
    function showCountdown() {}
    function renderBoard() {}
    function gamePlay(game, answered) {
      shown.push(answered ? "sent" : game.choices.map((c) => c.title).join());
      return [];
    }
    return { render, sendAnswer };`,
  );
  const { render, sendAnswer } = make({ pathname: "/" }, storage, () => node, t, api, shown) as {
    render: (game: Game) => void;
    sendAnswer: (round: number, answer: object, block: object) => Promise<void>;
  };
  const answer = (round: number) =>
    sendAnswer(round, { choice: 0 }, { disabled: false, querySelectorAll: () => [] });
  return { shown, render, answer };
}

function round(titles: string, answered: boolean, number = 1): Game {
  return {
    round: number,
    phase: "guess",
    mode: "choices",
    choices: titles.split(",").map((title) => ({ title })),
    players: [{ id: 1, answered }],
  };
}

describe("blind test on the guests' page", () => {
  it("draws the round once, then once it is answered", async () => {
    const guest = gamePage();
    guest.render(round("a,b", false));
    guest.render(round("a,b", false));
    await guest.answer(1);
    // Pushed before the host had the answer, then after.
    guest.render(round("a,b", false));
    guest.render(round("a,b", true));
    expect(guest.shown).toEqual(["a,b", "sent"]);
    guest.render(round("c,d", false, 2));
    expect(guest.shown).toEqual(["a,b", "sent", "c,d"]);
  });

  it("asks again when the host replaces the track of the round (#455)", async () => {
    const guest = gamePage();
    guest.render(round("a,b", false));
    guest.render(round("c,d", false));
    expect(guest.shown).toEqual(["a,b", "c,d"]);
    await guest.answer(1);
    guest.render(round("c,d", true));
    guest.render(round("e,f", false));
    expect(guest.shown).toEqual(["a,b", "c,d", "sent", "e,f"]);
  });
});
