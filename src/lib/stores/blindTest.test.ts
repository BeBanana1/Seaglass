import { describe, expect, it } from "vitest";
import { roundChoice, roundChoices } from "./blindTest.svelte";

describe("rounds of the blind test (#460)", () => {
  it("offers no more rounds than the list has tracks", () => {
    expect(roundChoices(30)).toEqual([5, 10, 20]);
    expect(roundChoices(12)).toEqual([5, 10]);
    // Everything there is, under the smallest count.
    expect(roundChoices(4)).toEqual([5]);
  });

  it("keeps the count asked for while the list allows it, or the closest one under it", () => {
    expect(roundChoice(20, 30)).toBe(20);
    expect(roundChoice(20, 12)).toBe(10);
    expect(roundChoice(10, 4)).toBe(5);
    // Rounds of the last game, on a list of 7 tracks.
    expect(roundChoice(7, 30)).toBe(5);
  });
});
