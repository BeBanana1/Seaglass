import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { GainDraft, KEYBOARD_DELAY_MS } from "./gainDraft.svelte";
import type { EqFilter } from "./ipc";

const saved: EqFilter[] = [100, 200].map((freq) => ({ kind: "peaking", freq, gain: 0, q: 1 }));
const gains = (filters: EqFilter[] | null) => filters?.map((f) => f.gain) ?? null;

describe("GainDraft", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("shows every step and saves only the last one", async () => {
    const save = vi.fn(async (_: EqFilter[]) => {});
    const draft = new GainDraft(save);
    for (const gain of [1, 2, 3]) draft.set(saved, 0, gain);
    expect(gains(draft.filters)).toEqual([3, 0]);
    expect(save).not.toHaveBeenCalled();
    await draft.saveNow();
    expect(save).toHaveBeenCalledTimes(1);
    expect(gains(save.mock.calls[0][0])).toEqual([3, 0]);
    expect(draft.filters).toBeNull();
  });

  it("waits for the last key press", async () => {
    const save = vi.fn(async (_: EqFilter[]) => {});
    const draft = new GainDraft(save);
    for (const gain of [0.5, 1, 1.5]) {
      draft.set(saved, 1, gain);
      draft.saveSoon();
      await vi.advanceTimersByTimeAsync(KEYBOARD_DELAY_MS - 1);
    }
    expect(save).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(save).toHaveBeenCalledTimes(1);
    expect(gains(save.mock.calls[0][0])).toEqual([0, 1.5]);
  });

  it("saves once when the slider is left before the delay", async () => {
    const save = vi.fn(async (_: EqFilter[]) => {});
    const draft = new GainDraft(save);
    draft.set(saved, 0, 2);
    draft.saveSoon();
    await draft.saveNow();
    await vi.advanceTimersByTimeAsync(KEYBOARD_DELAY_MS * 2);
    await draft.saveNow();
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("does not save a pending gain over filters edited in the table", async () => {
    const save = vi.fn(async (_: EqFilter[]) => {});
    const draft = new GainDraft(save);
    draft.set(saved, 0, 2);
    draft.saveSoon();
    // Second filter removed, from the filters shown.
    await draft.replace(draft.filters!.slice(0, 1));
    await vi.advanceTimersByTimeAsync(KEYBOARD_DELAY_MS * 2);
    expect(save.mock.calls.map(([filters]) => gains(filters))).toEqual([[2]]);
    expect(draft.filters).toBeNull();
  });

  it("shows the profile again when a save throws", async () => {
    const draft = new GainDraft(async () => {
      throw new Error("refused");
    });
    draft.set(saved, 0, 2);
    await expect(draft.saveNow()).rejects.toThrow("refused");
    expect(draft.filters).toBeNull();
  });

  it("keeps a gain set while the previous one is being saved", async () => {
    let done = () => {};
    const save = vi.fn((_: EqFilter[]) => new Promise<void>((resolve) => (done = resolve)));
    const draft = new GainDraft(save);
    draft.set(saved, 0, 4);
    const first = draft.saveNow();
    // The profile received is still the old one: the first gain must not be lost.
    draft.set(saved, 1, -2);
    done();
    await first;
    expect(gains(draft.filters)).toEqual([4, -2]);
    const second = draft.saveNow();
    done();
    await second;
    expect(gains(save.mock.calls[1][0])).toEqual([4, -2]);
    expect(draft.filters).toBeNull();
  });
});
