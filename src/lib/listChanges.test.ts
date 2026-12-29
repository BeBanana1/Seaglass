import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ListOp, ListOpsResult } from "./ipc";
import type { UiToast } from "./stores/toasts.svelte";

const shown = vi.hoisted(() => ({ toasts: [] as UiToast[] }));
vi.mock("./stores/toasts.svelte", () => ({
  pushToast: (toast: UiToast) => shown.toasts.push(toast),
}));

import { undoListChanges, type ListUndo } from "./listChanges";

const insert = (index: number): ListOp => ({ op: "insert", index, trackId: 100 + index });

function result(over: Partial<ListOpsResult>): ListOpsResult {
  return { applied: 0, skipped: 0, undo: [], rest: [], error: null, ...over };
}

function undo(run: ListUndo["run"]) {
  return {
    run: vi.fn(run),
    changed: vi.fn(),
    done: (undone: number, skipped: number) =>
      skipped > 0 ? `${undone} back, ${skipped} not` : null,
    stopped: (undone: number, error: string) => `${undone} back, then ${error}`,
  };
}

describe("undoListChanges", () => {
  beforeEach(() => {
    shown.toasts = [];
  });

  it("says nothing when everything came back", async () => {
    const u = undo(async (ops) => result({ applied: ops.length }));
    await undoListChanges([insert(1), insert(2)], u);
    expect(shown.toasts).toEqual([]);
    expect(u.changed).toHaveBeenCalledOnce();
  });

  it("goes on from where the connection was lost (#402)", async () => {
    const answers = [
      result({ applied: 2, skipped: 1, rest: [insert(5), insert(6)], error: "offline" }),
      result({ applied: 2 }),
    ];
    const u = undo(async () => answers.shift()!);
    await undoListChanges([1, 2, 3, 6, 7].map(insert), u);
    expect(shown.toasts[0]).toMatchObject({ level: "error", message: "2 back, then offline" });

    shown.toasts[0].action!();
    await vi.waitFor(() => expect(u.changed).toHaveBeenCalledTimes(2));
    expect(u.run).toHaveBeenLastCalledWith([insert(5), insert(6)]);
    // Counted over both attempts.
    expect(shown.toasts[1]).toMatchObject({ level: "info", message: "4 back, 1 not" });
  });

  it("keeps the whole list when the call itself fails", async () => {
    const ops = [insert(1), insert(2)];
    const u = undo(() => Promise.reject("not signed in"));
    await undoListChanges(ops, u);
    expect(shown.toasts[0].message).toBe("not signed in");
    shown.toasts[0].action!();
    await vi.waitFor(() => expect(u.run).toHaveBeenCalledTimes(2));
    expect(u.run).toHaveBeenLastCalledWith(ops);
  });
});
