import { describe, expect, it } from "vitest";
import type { Theme, ThemeMode } from "./ipc";
import { modeOf, modeWith, themeInMode } from "./themeMode";
import { THEME_INFO } from "./themes";

const shown = (theme: Theme, themeMode: ThemeMode | null, systemDark = false) =>
  themeInMode({ theme, themeMode }, systemDark);

describe("light, dark or the device's mode (#513)", () => {
  it("is that of the theme until one is chosen: an update changes no theme", () => {
    for (const { id, scheme } of THEME_INFO) {
      expect(modeOf({ theme: id, themeMode: null })).toBe(scheme);
      for (const systemDark of [true, false]) expect(shown(id, null, systemDark)).toBe(id);
    }
  });

  it("shows the variant of the mode", () => {
    expect(shown("studio", "light")).toBe("studio-light");
    expect(shown("studio-light", "dark")).toBe("studio");
    expect(shown("studio-light", "light", true)).toBe("studio-light");
  });

  it("follows the device", () => {
    expect(shown("bauhaus", "system", true)).toBe("bauhaus-dark");
    expect(shown("bauhaus-dark", "system", false)).toBe("bauhaus");
  });

  it("leaves a theme without the other variant as it is", () => {
    for (const mode of ["light", "dark", "system"] as const) {
      expect(shown("cyberpunk", mode)).toBe("cyberpunk");
      expect(shown("midnight", mode, false)).toBe("midnight");
    }
  });
});

describe("modeWith", () => {
  it("keeps the mode when the theme goes with it, or has no other variant", () => {
    expect(modeWith("studio", "dark", false)).toBe("dark");
    expect(modeWith("studio", "system", true)).toBe("system");
    expect(modeWith("cyberpunk", "light", false)).toBe("light");
    expect(modeWith("midnight", "system", false)).toBe("system");
  });

  it("is that of a variant picked by name against the mode", () => {
    expect(modeWith("studio-light", "dark", false)).toBe("light");
    expect(modeWith("studio", "system", false)).toBe("dark");
  });

  it("always gives back the theme just picked", () => {
    for (const { id } of THEME_INFO)
      for (const mode of ["light", "dark", "system"] as const)
        for (const systemDark of [true, false])
          expect(shown(id, modeWith(id, mode, systemDark), systemDark)).toBe(id);
  });
});
