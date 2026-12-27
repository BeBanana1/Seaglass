import { describe, expect, it } from "vitest";
import { nextShuffle, suggesting } from "./shuffle";

describe("shuffle button", () => {
  it("has two positions without suggestions in the settings", () => {
    expect(nextShuffle({ shuffle: false, shuffleSuggestions: null })).toBe("on");
    expect(nextShuffle({ shuffle: true, shuffleSuggestions: null })).toBe("off");
  });

  it("goes through a third one with them", () => {
    expect(nextShuffle({ shuffle: true, shuffleSuggestions: false })).toBe("suggestions");
    expect(nextShuffle({ shuffle: true, shuffleSuggestions: true })).toBe("off");
    // Off, whatever the shuffle was last.
    expect(nextShuffle({ shuffle: false, shuffleSuggestions: true })).toBe("on");
    expect(nextShuffle({ shuffle: false, shuffleSuggestions: false })).toBe("on");
  });

  it("only shows suggestions while shuffling", () => {
    expect(suggesting({ shuffle: true, shuffleSuggestions: true })).toBe(true);
    expect(suggesting({ shuffle: false, shuffleSuggestions: true })).toBe(false);
    expect(suggesting({ shuffle: true, shuffleSuggestions: null })).toBe(false);
  });
});
