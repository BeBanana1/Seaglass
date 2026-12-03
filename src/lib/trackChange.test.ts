import { describe, expect, it } from "vitest";
import { EXPECT_MS, expectTrackChange, shouldAnnounce, takeTrackChange } from "./trackChange";

describe("shouldAnnounce", () => {
  it("announces a new track asked for in time", () => {
    expect(shouldAnnounce(1, 2, 1000, 2000, false)).toBe(true);
  });

  it("ignores the same track, no track, a late change and a blind test", () => {
    expect(shouldAnnounce(2, 2, 1000, 2000, false)).toBe(false);
    expect(shouldAnnounce(2, null, 1000, 2000, false)).toBe(false);
    expect(shouldAnnounce(1, 2, 2001, 2000, false)).toBe(false);
    expect(shouldAnnounce(1, 2, 1000, 2000, true)).toBe(false);
  });

  it("announces the first track played", () => {
    expect(shouldAnnounce(null, 2, 1000, 2000, false)).toBe(true);
  });
});

describe("takeTrackChange", () => {
  it("is true once after a command, then false for an automatic advance", () => {
    expectTrackChange(10_000);
    expect(takeTrackChange(1, 2, false, 10_500)).toBe(true);
    expect(takeTrackChange(2, 3, false, 10_600)).toBe(false);
  });

  it("forgets a command once the delay is over", () => {
    expectTrackChange(20_000);
    expect(takeTrackChange(1, 2, false, 20_000 + EXPECT_MS + 1)).toBe(false);
  });

  it("is false long after any command", () => {
    expect(takeTrackChange(1, 2, false, 10 ** 12)).toBe(false);
  });
});
