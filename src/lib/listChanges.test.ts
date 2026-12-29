import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ListOp, ListOpsResult, ListPlan } from "./ipc";
import type { UiToast } from "./stores/toasts.svelte";

const shown = vi.hoisted(() => ({ toasts: [] as UiToast[] }));
vi.mock("./stores/toasts.svelte", () => ({
  pushToast: (toast: UiToast) => shown.toasts.push(toast),
}));

import { undoListChanges, type ListUndo } from "./listChanges";

const insert = (index: number): ListOp => ({ op: "insert", index, trackId: 100 + index });
const plan = (...ops: ListOp[]): ListPlan => ({ unsure: null, ops });

function result(over: Partial<ListOpsResult>): ListOpsResult {
  return { applied: 0, skipped: 0, undo: null, rest: null, error: null, ...over };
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
    const u = undo(async (plan) => result({ applied: plan.ops.length }));
    await undoListChanges(plan(insert(1), insert(2)), u);
    expect(shown.toasts).toEqual([]);
    expect(u.changed).toHaveBeenCalledOnce();
  });

  it("goes on from where the connection was lost (#402)", async () => {
    const answers = [
      result({ applied: 2, skipped: 1, rest: plan(insert(5), insert(6)), error: "offline" }),
      result({ applied: 2 }),
    ];
    const u = undo(async () => answers.shift()!);
    await undoListChanges(plan(...[1, 2, 3, 6, 7].map(insert)), u);
    expect(shown.toasts[0]).toMatchObject({ level: "error", message: "2 back, then offline" });

    shown.toasts[0].action!();
    await vi.waitFor(() => expect(u.changed).toHaveBeenCalledTimes(2));
    expect(u.run).toHaveBeenLastCalledWith(plan(insert(5), insert(6)));
    // Counted over both attempts.
    expect(shown.toasts[1]).toMatchObject({ level: "info", message: "4 back, 1 not" });
  });

  it("keeps the whole list when the call itself fails", async () => {
    const ops = plan(insert(1), insert(2));
    const u = undo(() => Promise.reject("not signed in"));
    await undoListChanges(ops, u);
    expect(shown.toasts[0].message).toBe("not signed in");
    shown.toasts[0].action!();
    await vi.waitFor(() => expect(u.run).toHaveBeenCalledTimes(2));
    expect(u.run).toHaveBeenLastCalledWith(ops);
  });

  it("hands back the change whose answer was lost (#450)", async () => {
    const rest: ListPlan = {
      unsure: {
        sent: [insert(3)],
        version: { etag: '"7"', count: 12 },
        ifMade: [],
        doneIfMade: 1,
        ifNot: [insert(3)],
      },
      ops: [insert(4)],
    };
    const answers = [result({ applied: 1, rest, error: "offline" }), result({ applied: 2 })];
    const u = undo(async () => answers.shift()!);
    await undoListChanges(plan(insert(2), insert(3), insert(4)), u);
    shown.toasts[0].action!();
    await vi.waitFor(() => expect(u.run).toHaveBeenLastCalledWith(rest));
  });

  it("does not go on in a list changed elsewhere (#450)", async () => {
    const u = undo(async () => result({ error: "changed" }));
    await undoListChanges(plan(insert(1)), u);
    expect(shown.toasts[0].message).toBe("changed");
    expect(shown.toasts[0].action).toBeUndefined();
  });
});
