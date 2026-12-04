import { afterEach, describe, expect, it } from "vitest";
import { i18n } from "./i18n.svelte";
import { defaultPeriod, defaultRule, formatSmartRule, summarizeSmartList } from "./smartRules";

afterEach(() => {
  i18n.lang = "fr";
});

describe("smartRules", () => {
  it("creates valid default rules and periods", () => {
    expect(defaultPeriod("allTime")).toBeNull();
    expect(defaultPeriod("lastDays")).toEqual({ kind: "lastDays", days: 30 });
    expect(defaultPeriod("lastMonths")).toEqual({ kind: "lastMonths", months: 6 });
    expect(defaultPeriod("year")?.kind).toBe("year");
    expect(defaultRule("hiResOnly")).toEqual({ kind: "hiResOnly" });
    expect(defaultRule("playCount")).toEqual({
      kind: "playCount",
      op: "atLeast",
      count: 3,
      period: null,
    });
  });

  it("formats rules and summarizes lists in French and English", () => {
    expect(
      formatSmartRule({
        kind: "playCount",
        op: "atLeast",
        count: 5,
        period: { kind: "lastDays", days: 30 },
      }),
    ).toBe("au moins 5 écoutes (sur 30 jours)");
    expect(formatSmartRule({ kind: "playCount", op: "atMost", count: 0, period: null })).toBe(
      "jamais écouté",
    );
    expect(formatSmartRule({ kind: "liked", period: { kind: "year", year: 2025 } })).toBe(
      "liké (en 2025)",
    );
    expect(formatSmartRule({ kind: "followedArtist" })).toBe("artiste suivi");
    expect(formatSmartRule({ kind: "hiResOnly" })).toBe("Hi-Res");
    expect(formatSmartRule({ kind: "explicit", explicit: false })).toBe("non explicite");

    const summaryFr = summarizeSmartList({
      rules: [{ kind: "notPlayedFor", months: 6 }, { kind: "hiResOnly" }],
      sort: "mostPlayed",
      limit: 50,
    });
    expect(summaryFr).toBe("pas écouté depuis 6 mois · Hi-Res · Plus écoutés · max 50");

    i18n.lang = "en";
    const summaryEn = summarizeSmartList({
      rules: [
        { kind: "liked", period: { kind: "lastMonths", months: 3 } },
        { kind: "explicit", explicit: true },
      ],
      sort: "recentlyLiked",
      limit: 25,
    });
    expect(summaryEn).toBe("liked (last 3 months) · explicit · Recently liked · max 25");
  });
});
