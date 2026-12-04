import type { BlindRoundResult } from "../../lib/ipc";
import { t } from "../../lib/i18n.svelte";

/** Translated verdict label for a revealed blind test round. */
export function roundVerdict(r: BlindRoundResult): string {
  if (r.correct !== null)
    return r.title
      ? t.blindTest.right
      : r.chosen === null
        ? t.blindTest.passed
        : t.blindTest.missed;
  if (r.title && r.artist) return t.blindTest.both;
  if (r.title) return t.blindTest.titleOnly;
  if (r.artist) return t.blindTest.artistOnly;
  return r.answer === null ? t.blindTest.passed : t.blindTest.missed;
}
