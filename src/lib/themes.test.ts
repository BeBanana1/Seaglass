import { type AST, parse } from "svelte/compiler";
import { describe, expect, it } from "vitest";
import {
  familyOf,
  galleryFamilies,
  iconFamilyOf,
  THEME_INFO,
  themeInfo,
  toggleFavorite,
  variantFor,
  variants,
} from "./themes";

describe("theme catalog", () => {
  it("each family starts with a theme that belongs to it", () => {
    for (const t of THEME_INFO) expect(familyOf(t.family)).toBe(t.family);
  });

  it("assigns one of the three icon families to every theme", () => {
    for (const t of THEME_INFO) {
      expect(["light", "regular", "bold"]).toContain(t.icons);
    }
    expect(iconFamilyOf("seaglass")).toBe("regular");
    expect(iconFamilyOf("studio")).toBe("light");
    expect(iconFamilyOf("bauhaus")).toBe("bold");
    expect(iconFamilyOf("acidwave")).toBe("bold");
    expect(iconFamilyOf("aero")).toBe("regular");
    expect(iconFamilyOf("alloy-dark")).toBe("bold");
  });

  it("groups the light and dark variants", () => {
    expect(variants("alloy").map((v) => v.id)).toEqual(["alloy", "alloy-dark"]);
    expect(variants("bauhaus").map((v) => v.id)).toEqual(["bauhaus", "bauhaus-dark"]);
    expect(familyOf("neumorph-dark")).toBe("neumorph");
    expect(variants("midnight").map((v) => v.id)).toEqual(["midnight"]);
  });

  it("lists the light variant first, also when the dark one came first (#513)", () => {
    expect(variants("studio").map((v) => v.id)).toEqual(["studio-light", "studio"]);
    for (const family of galleryFamilies("all", [])) {
      const schemes = variants(family).map((v) => v.scheme);
      if (schemes.length > 1) expect(schemes).toEqual(["light", "dark"]);
    }
  });
});

describe("galleryFamilies", () => {
  it("one thumbnail per family, in catalog order", () => {
    const all = galleryFamilies("all", []);
    expect(all).toHaveLength(23);
    expect(all).not.toContain("alloy-dark");
    expect(all.slice(0, 3)).toEqual(["seaglass", "studio", "atelier"]);
  });

  it("puts the favorites first, in catalog order", () => {
    const all = galleryFamilies("all", ["terminal", "studio"]);
    expect(all.slice(0, 3)).toEqual(["studio", "terminal", "seaglass"]);
  });

  it("filters the favorites", () => {
    expect(galleryFamilies("favorites", ["alloy", "atelier"])).toEqual(["atelier", "alloy"]);
    expect(galleryFamilies("favorites", [])).toEqual([]);
  });

  it("a family with both variants passes both mode filters", () => {
    const light = galleryFamilies("light", []);
    const dark = galleryFamilies("dark", []);
    expect(light).toContain("alloy");
    expect(dark).toContain("alloy");
    expect(light).not.toContain("midnight");
    expect(dark).not.toContain("desert");
  });
});

describe("variantFor", () => {
  it("keeps the current theme if it is in the family", () => {
    for (const { id, family } of THEME_INFO) {
      expect(variantFor(family, id, "all")).toBe(id);
      expect(variantFor(family, id, "favorites")).toBe(id);
    }
  });

  it("follows the mode filter, also in the family of the current theme", () => {
    expect(variantFor("neumorph", "atelier", "dark")).toBe("neumorph-dark");
    expect(variantFor("studio", "studio-light", "dark")).toBe("studio");
    expect(variantFor("studio", "studio", "light")).toBe("studio-light");
    for (const { id } of THEME_INFO)
      for (const filter of ["light", "dark"] as const)
        for (const family of galleryFamilies(filter, []))
          expect(themeInfo(variantFor(family, id, filter)).scheme).toBe(filter);
  });

  it("otherwise the mode of the current theme", () => {
    expect(variantFor("alloy", "studio", "all")).toBe("alloy-dark");
    expect(variantFor("alloy", "atelier", "favorites")).toBe("alloy");
  });

  it("a theme with no variant stays itself", () => {
    expect(variantFor("midnight", "atelier", "light")).toBe("midnight");
  });
});

describe("toggleFavorite", () => {
  it("adds at the end, removes without moving the others", () => {
    expect(toggleFavorite(["studio"], "alloy")).toEqual(["studio", "alloy"]);
    expect(toggleFavorite(["studio", "alloy", "riso"], "alloy")).toEqual(["studio", "riso"]);
  });
});

/** Every Svelte component and view, as text (Vite, no Node types needed). */
const svelteSources = import.meta.glob<string>("/src/**/*.svelte", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** Every node under `value` in a tree parsed by Svelte. */
function* nodesOf(value: unknown): Generator<{ type?: unknown }> {
  if (typeof value !== "object" || value === null) return;
  if (!Array.isArray(value)) yield value;
  for (const child of Object.values(value)) yield* nodesOf(child);
}

/** True if an element of the component has the bare class `name`, as a word of its `class`
 *  attribute or as a `class:` directive. Parsed by Svelte's own compiler: its scripts and styles
 *  are not markup, whatever their tags look like. */
function usesClass(source: string, name: string): boolean {
  for (const node of nodesOf(parse(source, { modern: true }).fragment)) {
    if (node.type === "ClassDirective" && (node as AST.ClassDirective).name === name) return true;
    if (node.type !== "Attribute" || (node as AST.Attribute).name !== "class") continue;
    const { value } = node as AST.Attribute;
    if (!Array.isArray(value)) continue;
    // An expression stuck to a word makes another class of it (`row{suffix}`).
    const words = value.map((part) => (part.type === "Text" ? part.data : "{}")).join("");
    if (words.split(/\s+/).includes(name)) return true;
  }
  return false;
}

describe("theme class isolation (#267)", () => {
  it("finds a bare class in the markup only", () => {
    expect(usesClass(`<div class="card row"></div>`, "row")).toBe(true);
    expect(usesClass(`{#if a}<p class="row {b}">x</p>{/if}`, "row")).toBe(true);
    expect(usesClass(`<Card class="row" />`, "row")).toBe(true);
    expect(usesClass(`<div class:row={active}></div>`, "row")).toBe(true);
    expect(usesClass(`<div class="track-row row{size}" class:rows={a}></div>`, "row")).toBe(false);
    expect(
      usesClass(
        `<script>const a = '<i class="row">';</script >\n<p>x</p>\n<style>.row { top: 0 }</style >`,
        "row",
      ),
    ).toBe(false);
  });

  it("reserves the bare .row class for TrackRow.svelte", () => {
    // Theme stylesheets target `.row:hover` and `.row.active` for track rows; any other
    // element with the bare `row` class inherits those styles unintentionally.
    const offenders: string[] = [];
    for (const [file, text] of Object.entries(svelteSources)) {
      if (file === "/src/components/TrackRow.svelte") continue;
      if (usesClass(text, "row")) offenders.push(file);
    }
    expect(Object.keys(svelteSources).length).toBeGreaterThan(50);
    expect(offenders).toEqual([]);
  });
});
