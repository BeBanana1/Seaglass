// Undo of changes made to a list (removal of several tracks, clean-up): the backend skips the
// tracks that cannot come back and stops at the first other error, with what is left to do.
import type { ListOpsResult, ListPlan } from "./ipc";
import { t } from "./i18n.svelte";
import { pushToast } from "./stores/toasts.svelte";

export interface ListUndo {
  run: (plan: ListPlan) => Promise<ListOpsResult>;
  /** The list (may have) changed: to be read again. */
  changed: () => void;
  /** Message once everything was handled; `null`: nothing to say. */
  done: (undone: number, skipped: number) => string | null;
  /** Message of an undo stopped by an error. */
  stopped: (undone: number, error: string) => string;
}

/** Applies `plan`, the undo of a result. Stopped halfway (connection lost), the toast offers to go
 *  on from there: what is left is only known here (#402), with the change whose answer was lost,
 *  looked up by the backend first (#450). `before`: what the previous attempts did. */
export async function undoListChanges(
  plan: ListPlan,
  undo: ListUndo,
  before = { undone: 0, skipped: 0 },
) {
  // A refused call changed nothing: everything is left to do.
  const result = await undo.run(plan).catch((e) => ({
    applied: 0,
    skipped: 0,
    rest: plan,
    error: String(e),
  }));
  const undone = before.undone + result.applied;
  const skipped = before.skipped + result.skipped;
  if (result.error) {
    const { rest } = result;
    pushToast({
      level: "error",
      message: undone > 0 ? undo.stopped(undone, result.error) : result.error,
      ...(rest && {
        action: () => void undoListChanges(rest, undo, { undone, skipped }),
        actionLabel: t.common.goOn,
      }),
    });
  } else {
    const message = undo.done(undone, skipped);
    if (message) pushToast({ level: "info", message });
  }
  undo.changed();
}
