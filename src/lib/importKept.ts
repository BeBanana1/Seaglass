// Tracks ticked in "To check" on the import page (#292): a new search returns the whole playlist
// again, whose positions may have changed.
import type { ImportItem } from "./ipc";

const keyOf = (item: ImportItem) =>
  item.track && JSON.stringify([item.title, item.artist, item.track.id]);

/** Positions, in `after`, of the tracks ticked in `before`: same original track, same track found. */
export function keptAgain(
  before: ImportItem[],
  kept: ReadonlySet<number>,
  after: ImportItem[],
): Set<number> {
  const ticked = new Set([...kept].map((index) => before[index] && keyOf(before[index])));
  return new Set(
    after.flatMap((item, index) => {
      const key = keyOf(item);
      return key && ticked.has(key) ? [index] : [];
    }),
  );
}
