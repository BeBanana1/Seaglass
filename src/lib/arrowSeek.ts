/** Seconds an arrow key moves the playback position by (#414), like the volume's step of 5. */
const STEP = 5;

/** A slider treats ↑ like → and ↓ like ←. */
const DIRECTIONS: Record<string, 1 | -1 | undefined> = {
  ArrowRight: 1,
  ArrowUp: 1,
  ArrowLeft: -1,
  ArrowDown: -1,
};

type Key = Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">;

/** Position that this key leads to from `position`, `null` if it is not an arrow on its own (the
 *  app's shortcuts have a modifier). */
export function arrowSeek(e: Key, position: number, duration: number): number | null {
  const direction = DIRECTIONS[e.key];
  if (!direction || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return null;
  return Math.max(0, Math.min(duration, position + direction * STEP));
}
