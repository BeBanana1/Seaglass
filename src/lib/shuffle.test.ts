import { describe, expect, it } from "vitest";
import { nextShuffle, suggesting } from "./shuffle";

describe("shuffle button", () => {
  it("goes through its three positions", () => {
    expect(nextShuffle({ shuffle: false, shuffleSuggestions: false })).toBe("on");
    expect(nextShuffle({ shuffle: true, shuffleSuggestions: false })).toBe("suggestions");
    expect(nextShuffle({ shuffle: true, shuffleSuggestions: true })).toBe("off");
    // The same way when the shuffle last had suggestions.
    expect(nextShuffle({ shuffle: false, shuffleSuggestions: true })).toBe("on");
  });

  it("has two on a mix or a radio", () => {
    expect(nextShuffle({ shuffle: false, shuffleSuggestions: null })).toBe("on");
    expect(nextShuffle({ shuffle: true, shuffleSuggestions: null })).toBe("off");
  });

  it("only shows suggestions while shuffling", () => {
    expect(suggesting({ shuffle: true, shuffleSuggestions: true })).toBe(true);
    expect(suggesting({ shuffle: false, shuffleSuggestions: true })).toBe(false);
    expect(suggesting({ shuffle: true, shuffleSuggestions: null })).toBe(false);
  });
});
