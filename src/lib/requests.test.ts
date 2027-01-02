import { describe, expect, it } from "vitest";
import { latestRequest } from "./requests";

describe("latestRequest", () => {
  it("only keeps the last request", () => {
    const requests = latestRequest();
    const first = requests.start();
    expect(first()).toBe(false);
    const second = requests.start();
    expect(first()).toBe(true);
    expect(second()).toBe(false);
  });

  it("drops what is under way once cancelled, not what starts next", () => {
    const requests = latestRequest();
    const before = requests.start();
    requests.cancel();
    expect(before()).toBe(true);
    expect(requests.start()()).toBe(false);
  });

  it("keeps an answer out of order from replacing a newer one", async () => {
    const requests = latestRequest();
    const shown: string[] = [];
    const ask = async (answer: string, after: Promise<void>) => {
      const stale = requests.start();
      await after;
      if (!stale()) shown.push(answer);
    };
    let release = () => {};
    const slow = ask("old", new Promise((done) => (release = done)));
    await ask("new", Promise.resolve());
    release();
    await slow;
    expect(shown).toEqual(["new"]);
  });
});
