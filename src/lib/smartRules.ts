// Pure helpers for custom smart playlist rules (#153): defaults and localized summaries.

import type { CustomSmartList, SmartPeriod, SmartRule } from "./ipc";
import { t } from "./i18n.svelte";

export type RuleKind = SmartRule["kind"];
export type PeriodKind = "allTime" | SmartPeriod["kind"];

export const RULE_KINDS: RuleKind[] = [
  "playCount",
  "notPlayedFor",
  "liked",
  "followedArtist",
  "hiResOnly",
  "explicit",
];

export const PERIOD_KINDS: PeriodKind[] = ["allTime", "lastDays", "lastMonths", "year"];

export const MAX_SMART_RULES = 20;
export const MAX_SMART_LIMIT = 500;
export const DEFAULT_SMART_LIMIT = 50;

export function defaultPeriod(kind: PeriodKind): SmartPeriod | null {
  switch (kind) {
    case "allTime":
      return null;
    case "lastDays":
      return { kind: "lastDays", days: 30 };
    case "lastMonths":
      return { kind: "lastMonths", months: 6 };
    case "year":
      return { kind: "year", year: new Date().getFullYear() };
  }
}

export function defaultRule(kind: RuleKind): SmartRule {
  switch (kind) {
    case "playCount":
      return { kind: "playCount", op: "atLeast", count: 3, period: null };
    case "notPlayedFor":
      return { kind: "notPlayedFor", months: 6 };
    case "liked":
      return { kind: "liked", period: null };
    case "followedArtist":
      return { kind: "followedArtist" };
    case "hiResOnly":
      return { kind: "hiResOnly" };
    case "explicit":
      return { kind: "explicit", explicit: false };
  }
}

export function formatPeriod(period: SmartPeriod | null): string | null {
  if (!period) return null;
  const s = t.views.smart.summary;
  switch (period.kind) {
    case "lastDays":
      return s.periodLastDays(period.days);
    case "lastMonths":
      return s.periodLastMonths(period.months);
    case "year":
      return s.periodYear(period.year);
  }
}

export function formatSmartRule(rule: SmartRule): string {
  const s = t.views.smart.summary;
  switch (rule.kind) {
    case "playCount":
      return s.rulePlayCount(rule.op, rule.count, formatPeriod(rule.period));
    case "notPlayedFor":
      return s.ruleNotPlayedFor(rule.months);
    case "liked":
      return s.ruleLiked(formatPeriod(rule.period));
    case "followedArtist":
      return s.ruleFollowedArtist;
    case "hiResOnly":
      return s.ruleHiResOnly;
    case "explicit":
      return s.ruleExplicit(rule.explicit);
  }
}

export function summarizeSmartList(
  list: Pick<CustomSmartList, "rules" | "sort" | "limit">,
): string {
  const rulesText = list.rules.map(formatSmartRule).join(" · ");
  const sortText = t.views.smart.editor.sorts[list.sort];
  return t.views.smart.summary.line(rulesText, sortText, list.limit);
}
