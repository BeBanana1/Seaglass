import { describe, expect, it } from "vitest";
import { keptAgain } from "./importKept";
import type { ImportItem, Track } from "./ipc";

const item = (title: string, id: number | null): ImportItem => ({
  title,
  artist: "X",
  track: id === null ? null : ({ id } as unknown as Track),
  sure: false,
  failed: id === null,
});

describe("keptAgain", () => {
  it("ticks the same tracks again, wherever they are now", () => {
    const before = [item("A", 1), item("B", 2), item("C", null), item("D", 4)];
    const after = [item("New", 9), item("A", 1), item("B", 2), item("C", 3), item("D", 5)];
    // D was ticked, but the search found another track this time.
    expect(keptAgain(before, new Set([1, 3]), after)).toEqual(new Set([2]));
    expect(keptAgain(before, new Set(), after)).toEqual(new Set());
    // Not looked up: nothing to tick.
    expect(keptAgain(before, new Set([2]), [item("C", null)])).toEqual(new Set());
  });
});
