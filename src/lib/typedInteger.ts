/** Whole number typed in a field, brought back within its bounds; `null` when there is none. */
export function typedInteger(raw: string, min: number, max: number): number | null {
  const typed = raw.trim() === "" ? NaN : Math.round(Number(raw));
  return Number.isFinite(typed) ? Math.min(max, Math.max(min, typed)) : null;
}
