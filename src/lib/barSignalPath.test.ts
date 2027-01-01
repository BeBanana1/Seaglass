import { describe, expect, it } from "vitest";
import { detailedRoom } from "./barSignalPath";
import { THEME_INFO } from "./themes";

describe("detailedRoom", () => {
  it("is for both Studio variants alone when the theme decides", () => {
    const detailed = THEME_INFO.filter((t) => detailedRoom("theme", t.id) !== null);
    expect(detailed.map((t) => t.id)).toEqual(["studio-light", "studio"]);
  });

  it("follows the choice in every theme", () => {
    for (const { id } of THEME_INFO) {
      expect(detailedRoom("detailed", id)).not.toBeNull();
      expect(detailedRoom("compact", id)).toBeNull();
    }
  });

  it("takes less room in Studio, whose bar has no margins", () => {
    expect(detailedRoom("theme", "studio")).toBe("(min-width: 1181px)");
    expect(detailedRoom("detailed", "studio")).toBe("(min-width: 1181px)");
    expect(detailedRoom("detailed", "bauhaus")).toBe("(min-width: 1280px)");
  });
});
