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

  it("resolves distinct fill paths for every solid-state icon", () => {
    for (const name of [
      "bookmark",
      "feed",
      "heart",
      "home",
      "library",
      "moon",
      "pin",
      "search",
      "sparkle",
      "star",
    ] as const) {
      expect(resolveIcon("fill", name)).not.toEqual(resolveIcon("regular", name));
    }
    for (const solid of ["next", "pause", "play", "previous"] as const) {
      expect(resolveIcon("light", solid)).toEqual(resolveIcon("fill", solid));
    }
  });

  it("falls back to the requested theme family when an icon has no fill variant", () => {
    expect(resolveIcon("fill", "settings", "bold")).toEqual(resolveIcon("bold", "settings"));
    expect(resolveIcon("fill", "settings", "bold")).not.toEqual(resolveIcon("regular", "settings"));
  });
});
