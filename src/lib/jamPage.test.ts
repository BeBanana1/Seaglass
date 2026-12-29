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
  /** Missing from a host up to 0.7.0. */
  dealt?: number;
  phase: "guess" | "revealed";
  mode: "choices" | "typing";
  choices: { title: string }[];
  players: { id: number; answered: boolean }[];
};

/** Page of player 1, whose answers the host takes. `shown`: each time the round was drawn, the
 *  titles offered ("" when typing), or "sent" once answered. */
function gamePage() {
  const shown: string[] = [];
  const sent: object[] = [];
  const node = { hidden: false, textContent: "", replaceChildren: () => {} };
  const api = (_: string, body: object) => {
    sent.push(body);
    return Promise.resolve({ player: 1 });
  };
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
      const titles = game.choices.map((c) => c.title).join();
      shown.push(game.phase === "revealed" ? "revealed" : answered ? "sent" : titles);
      return [];
    }
    return { render, sendAnswer };`,
  );
  const { render, sendAnswer } = make({ pathname: "/" }, storage, () => node, t, api, shown) as {
    render: (game: Game | null) => void;
    sendAnswer: (game: Game, answer: object, block: object) => Promise<void>;
  };
  const answer = (game: Game) =>
    sendAnswer(game, { choice: 0 }, { disabled: false, querySelectorAll: () => [] });
  return { shown, sent, render, answer };
}

/** `dealt`th track of the game, for round 1 unless said otherwise. */
function track(dealt: number, titles: string, answered = false, more: Partial<Game> = {}): Game {
  return {
    round: 1,
    dealt,
    phase: "guess",
    mode: titles ? "choices" : "typing",
    choices: titles ? titles.split(",").map((title) => ({ title })) : [],
    players: [{ id: 1, answered }],
    ...more,
  };
}

describe("blind test on the guests' page", () => {
  it("draws the round once, then once it is answered", async () => {
    const guest = gamePage();
    guest.render(track(1, "a,b"));
    guest.render(track(1, "a,b"));
    await guest.answer(track(1, "a,b"));
    // Pushed before the host had the answer, then after.
    guest.render(track(1, "a,b"));
    guest.render(track(1, "a,b", true));
    expect(guest.shown).toEqual(["a,b", "sent"]);
    guest.render(track(1, "", false, { phase: "revealed" }));
    guest.render(track(2, "c,d", false, { round: 2 }));
    expect(guest.shown).toEqual(["a,b", "sent", "revealed", "c,d"]);
  });

  // The host's word that it had the answer may never come: the next state is already about the
  // other track (#461).
  for (const [mode, before, after] of [
    ["choices", "a,b", "c,d"],
    ["typing", "", ""],
  ]) {
    it(`asks again when the host replaces the track of the round (#455): ${mode}`, async () => {
      const guest = gamePage();
      guest.render(track(1, before));
      await guest.answer(track(1, before));
      guest.render(track(2, after));
      expect(guest.shown).toEqual([before, "sent", after]);

      await guest.answer(track(2, after));
      guest.render(track(2, after, true));
      guest.render(track(3, after));
      expect(guest.shown).toEqual([before, "sent", after, "sent", after]);
    });
  }

  it("asks again when the track is replaced while the answer is on its way (#461)", async () => {
    const guest = gamePage();
    guest.render(track(1, "a,b"));
    const answered = guest.answer(track(1, "a,b"));
    guest.render(track(2, "c,d"));
    await answered;
    expect(guest.shown).toEqual(["a,b", "c,d"]);
    // The host can tell which one it was for.
    expect(guest.sent).toEqual([{ round: 1, dealt: 1, name: undefined, choice: 0 }]);
  });

  it("asks in the first round of the next game", async () => {
    const guest = gamePage();
    guest.render(track(1, "a,b"));
    await guest.answer(track(1, "a,b"));
    guest.render(track(1, "", false, { phase: "revealed" }));
    guest.render(track(1, "c,d"));
    expect(guest.shown).toEqual(["a,b", "sent", "revealed", "c,d"]);
  });

  it("follows a host that only gives the round", async () => {
    const old = (round: number, titles: string, answered = false): Game => {
      const { dealt: _, ...game } = track(0, titles, answered, { round });
      return game;
    };
    const guest = gamePage();
    guest.render(old(1, "a,b"));
    await guest.answer(old(1, "a,b"));
    guest.render(old(1, "a,b", true));
    guest.render(old(2, "c,d"));
    guest.render(old(2, "e,f"));
    expect(guest.shown).toEqual(["a,b", "sent", "c,d", "e,f"]);
  });
});
