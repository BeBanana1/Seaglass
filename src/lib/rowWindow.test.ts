import { describe, expect, it } from "vitest";
import { CHUNK, chunkCount, chunkOf, RowWindow } from "./rowWindow.svelte";

const move = (chunk: number, near: boolean, height = CHUNK * 52, rows = CHUNK) => ({
  chunk,
  near,
  height,
  rows,
});
const shown = (w: RowWindow, chunks = 12) =>
  Array.from({ length: chunks }, (_, i) => i).filter((i) => w.has(i));

describe("chunks", () => {
  it("cover every row", () => {
    expect(chunkCount(0)).toBe(0);
    expect(chunkCount(CHUNK)).toBe(1);
    expect(chunkCount(CHUNK + 1)).toBe(2);
    expect(chunkOf(CHUNK - 1)).toBe(0);
    expect(chunkOf(CHUNK)).toBe(1);
  });
});

describe("RowWindow", () => {
  it("shows the first rows before anything is known of the screen", () => {
    expect(shown(new RowWindow())).toEqual([0, 1]);
  });

  it("follows the screen", () => {
    const w = new RowWindow();
    w.moved([move(0, true), move(1, true), move(2, true), move(3, false)]);
    expect(shown(w)).toEqual([0, 1, 2]);
    w.moved([move(0, false), move(3, true)]);
    expect(shown(w)).toEqual([1, 2, 3]);
    // A jump: everything changes at once.
    w.moved([move(1, false), move(2, false), move(3, false), move(9, true)]);
    expect(shown(w)).toEqual([9]);
  });

  it("keeps a chunk that is in use until it is released", () => {
    let focused: number | null = 1;
    const w = new RowWindow((chunk) => chunk === focused);
    w.moved([move(0, false), move(1, false), move(5, true)]);
    expect(shown(w)).toEqual([1, 5]);
    focused = null;
    w.moved([move(6, true)]);
    expect(shown(w)).toEqual([5, 6]);
  });

  it("leaves an empty block of the height the rows had", () => {
    const w = new RowWindow();
    expect(w.height(4, CHUNK)).toBe(`calc(var(--row-height, 52px) * ${CHUNK})`);
    w.moved([move(1, false, CHUNK * 70)]);
    expect(w.height(1, CHUNK)).toBe(`${CHUNK * 70}px`);
    // A track was removed: the last chunk is shorter.
    expect(w.height(1, 3)).toBe("210px");
  });

  it("does not take the height of an empty block for a measure", () => {
    const w = new RowWindow();
    w.moved([move(8, false, 1)]);
    expect(w.height(8, CHUNK)).toContain("--row-height");
  });
});
