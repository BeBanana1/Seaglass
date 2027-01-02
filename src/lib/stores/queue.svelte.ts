// Mirror of the queue sent by the backend (`queue-state`).

import { commands, events, type QueueView } from "../ipc";

class QueueStore {
  /** `raw`: up to thousands of tracks, always replaced whole (#539). */
  view = $state.raw<QueueView>({
    manual: [],
    upcoming: [],
    radio: null,
    source: null,
    suggestedNow: false,
    suggestedFrom: null,
    suggestedNext: false,
  });
}

export const queue = new QueueStore();

/** What the "end of queue" sleep timer (gitea#436) targets, from the current track's source. */
export type SleepScope = "album" | "playlist" | "queue";

export function sleepScope(): SleepScope {
  const kind = queue.view.source?.kind;
  return kind === "album" || kind === "playlist" ? kind : "queue";
}

export async function initQueue() {
  await events.onQueueState((v) => (queue.view = v));
  queue.view = await commands.queueState();
}
