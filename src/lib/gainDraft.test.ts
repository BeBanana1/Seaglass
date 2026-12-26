import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { GainDraft, KEYBOARD_DELAY_MS } from "./gainDraft.svelte";
import type { EqFilter } from "./ipc";

const saved: EqFilter[] = [100, 200].map((freq) => ({ kind: "peaking", freq, gain: 0, q: 1 }));
const silent = async (_: EqFilter[]) => {};
const gains = (filters: EqFilter[] | null) => filters?.map((f) => f.gain) ?? null;

describe("GainDraft", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("shows every step and saves only the last one", async () => {
    const save = vi.fn(async (_: EqFilter[]) => {});
    const draft = new GainDraft(save, silent);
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
    const draft = new GainDraft(save, silent);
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
    const draft = new GainDraft(save, silent);
    draft.set(saved, 0, 2);
    draft.saveSoon();
    await draft.saveNow();
    await vi.advanceTimersByTimeAsync(KEYBOARD_DELAY_MS * 2);
    await draft.saveNow();
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("does not save a pending gain over filters edited in the table", async () => {
    const save = vi.fn(async (_: EqFilter[]) => {});
    const draft = new GainDraft(save, silent);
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
    }, silent);
    draft.set(saved, 0, 2);
    await expect(draft.saveNow()).rejects.toThrow("refused");
    expect(draft.filters).toBeNull();
  });

  it("keeps a gain set while the previous one is being saved", async () => {
    let done = () => {};
    const save = vi.fn((_: EqFilter[]) => new Promise<void>((resolve) => (done = resolve)));
    const draft = new GainDraft(save, silent);
    draft.set(saved, 0, 4);
    const first = draft.saveNow();
    await vi.advanceTimersByTimeAsync(0);
    // The profile received is still the old one: the first gain must not be lost.
    draft.set(saved, 1, -2);
    done();
    await first;
    expect(gains(draft.filters)).toEqual([4, -2]);
    const second = draft.saveNow();
    await vi.advanceTimersByTimeAsync(0);
    done();
    await second;
    expect(gains(save.mock.calls[1][0])).toEqual([4, -2]);
    expect(draft.filters).toBeNull();
  });

  /** Player and profile whose calls end when told to. */
  function slow() {
    const calls: string[] = [];
    const pending = new Map<string, () => void>();
    const call = (kind: string) => (filters: EqFilter[]) =>
      new Promise<void>((resolve) => {
        const name = `${kind} ${filters[0].gain}`;
        calls.push(name);
        pending.set(name, resolve);
      });
    const finish = async (name: string) => {
      pending.get(name)!();
      await vi.advanceTimersByTimeAsync(0);
    };
    return { calls, finish, draft: new GainDraft(call("save"), call("hear")) };
  }

  it("makes the latest gain heard, one call at a time", async () => {
    const { calls, finish, draft } = slow();
    for (const gain of [1, 2, 3]) draft.set(saved, 0, gain);
    expect(calls).toEqual(["hear 1"]);
    await finish("hear 1");
    expect(calls).toEqual(["hear 1", "hear 3"]);
    await finish("hear 3");
    draft.set(saved, 0, 4);
    expect(calls).toEqual(["hear 1", "hear 3", "hear 4"]);
  });

  it("saves after the gain on its way, without the ones it replaces", async () => {
    const { calls, finish, draft } = slow();
    draft.set(saved, 0, 1);
    draft.set(saved, 0, 2);
    void draft.saveNow();
    expect(calls).toEqual(["hear 1"]);
    await finish("hear 1");
    expect(calls).toEqual(["hear 1", "save 2"]);
    await finish("save 2");
    expect(calls).toHaveLength(2);
    expect(draft.filters).toBeNull();
  });

  it("makes gains set during a save heard again after it", async () => {
    const { calls, finish, draft } = slow();
    draft.set(saved, 0, 1);
    await finish("hear 1");
    void draft.saveNow();
    draft.set(saved, 0, 2);
    await finish("hear 2");
    expect(calls).toEqual(["hear 1", "save 1", "hear 2"]);
    // The player goes to the saved settings, 1 dB, with the slider still at 2.
    await finish("save 1");
    expect(calls.slice(3)).toEqual(["hear 2"]);
    expect(gains(draft.filters)).toEqual([2, 0]);
    void draft.saveNow();
    await finish("hear 2");
    await finish("save 2");
    expect(calls.slice(4)).toEqual(["save 2"]);
    expect(draft.filters).toBeNull();
  });

  it("still saves gains the player refused", async () => {
    const save = vi.fn(silent);
    const draft = new GainDraft(save, async () => {
      throw new Error("player stopped");
    });
    draft.set(saved, 0, 5);
    await draft.saveNow();
    expect(gains(save.mock.calls[0][0])).toEqual([5, 0]);
  });
});
