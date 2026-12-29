import { describe, expect, it } from "vitest";
import { dictionary } from "../i18n.svelte";
import { overlay } from "./mac";

/** Keys, places, packages and paths (`Documents\Seaglass`) macOS does not have. */
const FOREIGN =
  /\bCtrl\b|\bAlt\b|\bF11\b|Windows|Win \+|zone de notification|notification area|AppImage|\w\\\w/;

/** Shared strings that may keep them: never shown on macOS. */
const NOT_SHOWN = [
  // Exclusive mode is not offered (step 4 of #371).
  "settings.exclusiveHint",
];

/** Path and text of each string; for a function, its source. */
function texts(value: unknown, path = ""): [string, string][] {
  if (typeof value === "string") return [[path, value]];
  if (typeof value === "function") return [[path, String(value)]];
  if (!value || typeof value !== "object") return [];
  return Object.entries(value).flatMap(([key, v]) => texts(v, path ? `${path}.${key}` : key));
}

describe("macOS strings", () => {
  it.each(["fr", "en"] as const)("name no key or place of another system (%s)", (lang) => {
    const found = texts(dictionary(lang, true))
      .filter(([path, text]) => FOREIGN.test(text) && !NOT_SHOWN.includes(path))
      .map(([path]) => path);
    expect(found).toEqual([]);
  });

  it("leave the other systems' strings alone", () => {
    expect(dictionary("en", false).common.settingsHint).toBe("Settings (Ctrl+,)");
    expect(dictionary("en", true).common.settingsHint).toBe("Settings (⌘,)");
    expect(dictionary("en", true).common.logout).toBe(dictionary("en", false).common.logout);
  });
});

describe("overlay", () => {
  it("replaces only what is given, at any depth", () => {
    const base = { a: "a", nested: { b: "b", c: "c" } };
    expect(overlay(base, { nested: { c: "C" } })).toEqual({ a: "a", nested: { b: "b", c: "C" } });
    expect(base.nested.c).toBe("c");
  });
});
