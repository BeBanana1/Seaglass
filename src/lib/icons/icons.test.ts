import { describe, expect, it } from "vitest";
import { ICON_NAMES, ICON_WEIGHTS, resolveIcon } from "./index";

describe("icons", () => {
  it("parses every icon across every Phosphor weight", () => {
    for (const weight of ICON_WEIGHTS) {
      for (const name of ICON_NAMES) {
        const layers = resolveIcon(weight, name);
        expect(layers.length, `${weight}:${name}`).toBeGreaterThan(0);
        for (const layer of layers) {
          expect(layer.d.length, `${weight}:${name} d`).toBeGreaterThan(0);
        }
      }
    }
  });

  it("uses bold open arrows and chevrons in duotone so they stay open", () => {
    for (const name of ["back", "up", "down", "chevronRight"] as const) {
      expect(resolveIcon("duotone", name)).toEqual(resolveIcon("bold", name));
    }
  });

  it("resolves distinct fill paths for every solid-state icon", () => {
    for (const name of [
      "bookmark",
      "feed",
      "heart",
      "home",
      "library",
      "pause",
      "play",
      "search",
      "star",
    ] as const) {
      expect(resolveIcon("fill", name)).not.toEqual(resolveIcon("regular", name));
    }
  });

  it("keeps duotone secondary layers for dual-tone icons", () => {
    const house = resolveIcon("duotone", "home");
    expect(house.length).toBeGreaterThan(1);
    expect(house.some((l) => l.tone)).toBe(true);
  });
});
