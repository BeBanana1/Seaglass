import { describe, expect, it } from "vitest";
import { followRate } from "./player.svelte";

describe("followRate", () => {
  it("keeps the caller's rate on Android", () => {
    expect(followRate(1, true)).toBe(1);
    expect(followRate(30, true)).toBe(30);
  });

  it("never goes below 4 Hz on desktop (#120)", () => {
    expect(followRate(1, false)).toBe(4);
    expect(followRate(4, false)).toBe(4);
    expect(followRate(10, false)).toBe(10);
  });
});
