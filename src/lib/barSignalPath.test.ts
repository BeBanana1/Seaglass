import { describe, expect, it } from "vitest";
import { detailedInBar } from "./barSignalPath";
import { THEME_INFO } from "./themes";

describe("detailedInBar", () => {
  it("is for Studio alone when the theme decides", () => {
    const detailed = THEME_INFO.filter((t) => detailedInBar("theme", t.id, 1920));
    expect(detailed.map((t) => t.id)).toEqual(["studio"]);
  });

  it("follows the choice in every theme", () => {
    for (const { id } of THEME_INFO) {
      expect(detailedInBar("detailed", id, 1920)).toBe(true);
      expect(detailedInBar("compact", id, 1920)).toBe(false);
    }
  });

  it("leaves the chip in a window without the room, whatever the choice", () => {
    expect(detailedInBar("theme", "studio", 1180)).toBe(false);
    expect(detailedInBar("detailed", "studio", 1180)).toBe(false);
    expect(detailedInBar("detailed", "bauhaus", 1279)).toBe(false);
  });

  it("takes less room in Studio, whose bar has no margins", () => {
    expect(detailedInBar("theme", "studio", 1181)).toBe(true);
    expect(detailedInBar("detailed", "bauhaus", 1181)).toBe(false);
    expect(detailedInBar("detailed", "bauhaus", 1280)).toBe(true);
  });
});
