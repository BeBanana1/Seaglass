import { describe, expect, it } from "vitest";
import backdrop from "../components/backdrops/Backdrop.svelte?raw";
import { backgroundsOf, backgroundShown } from "./nowPlayingBackground";
import { FAMILIES, variants } from "./themes";

describe("background of Now playing (#530)", () => {
  it("only offers what changes something, the same in both variants", () => {
    expect(backgroundsOf("studio-light")).toEqual(["theme", "plain"]);
    expect(backgroundsOf("atelier-dark")).toEqual(["theme", "cover"]);
    expect(backgroundsOf("bauhaus")).toEqual(["theme", "cover", "plain"]);
    for (const family of FAMILIES) {
      for (const { id } of variants(family)) {
        expect(backgroundsOf(id), id).toEqual(backgroundsOf(family));
      }
    }
  });

  it("shows the theme's own for a choice it does not offer", () => {
    expect(backgroundShown("cover", "seaglass")).toBe("theme");
    expect(backgroundShown("plain", "midnight")).toBe("theme");
    expect(backgroundShown("plain", "seaglass-light")).toBe("plain");
    expect(backgroundShown("cover", "midnight")).toBe("cover");
  });

  /** A theme that gets a drawing, or loses it, changes what it can offer. */
  it("knows the themes without a drawing", () => {
    for (const family of FAMILIES) {
      const drawn = backdrop.includes(`family === "${family}"`);
      expect(backgroundsOf(family).includes("plain"), family).toBe(drawn);
    }
  });
});
