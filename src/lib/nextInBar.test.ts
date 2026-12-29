import { describe, expect, it } from "vitest";
import type { Track } from "./ipc";
import { nextInBar } from "./nextInBar";

const track = (id: number) => ({ id }) as Track;
const queue = (manual: number[], upcoming: number[], suggestedNext = false) => ({
  manual: manual.map(track),
  upcoming: upcoming.map(track),
  suggestedNext,
});

describe("nextInBar", () => {
  it("shows the manual queue first, then the rest of the context", () => {
    expect(nextInBar(queue([1, 2], [3]), "off", false)?.track.id).toBe(1);
    expect(nextInBar(queue([], [3, 4]), "all", false)?.track.id).toBe(3);
  });

  it("marks a suggestion, unless the manual queue comes before it", () => {
    expect(nextInBar(queue([], [3], true), "off", false)?.suggested).toBe(true);
    expect(nextInBar(queue([1], [3], true), "off", false)?.suggested).toBe(false);
  });

  it("shows nothing at the end of the queue, on repeat one or during a blind test", () => {
    expect(nextInBar(queue([], []), "off", false)).toBeNull();
    expect(nextInBar(queue([1], [3]), "one", false)).toBeNull();
    expect(nextInBar(queue([1], [3]), "off", true)).toBeNull();
  });
});
