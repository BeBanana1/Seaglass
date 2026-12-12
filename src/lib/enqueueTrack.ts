// "Play next" / "Add to queue" on one track (#239): row buttons, Android swipe and the
// track's context menu all go through here, so none of them forgets the toast.

import { commands, type Track } from "./ipc";
import { fullTitle } from "./format";
import { pushToast } from "./stores/toasts.svelte";
import { t } from "./i18n.svelte";

/** Adds `track` to the manual queue (`next`: at its head), then names it in a toast. */
export async function enqueueTrack(track: Track, next: boolean): Promise<void> {
  try {
    await (next ? commands.playNext(track.id) : commands.addToQueue(track.id));
    pushToast({ level: "info", message: t.menu.trackQueued(fullTitle(track), next) });
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}
