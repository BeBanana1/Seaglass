// What's new after an update (#515), shown by components/WhatsNew.svelte. The backend says what was
// not seen yet; `App.svelte` opens it once, when nothing else is on screen.

import { commands, type Highlight } from "../ipc";

export const whatsNew = $state<{
  /** In the dialog; none: it is closed. */
  shown: Highlight[];
  /** To show once after the update. */
  unseen: Highlight[];
  /** Those of the last update that had some: Settings › About and the command palette. */
  latest: Highlight[];
  /** "Full changelog" was clicked: Settings › About opens the log, once. */
  changelogAsked: boolean;
}>({ shown: [], unseen: [], latest: [], changelogAsked: false });

/** At launch. An error is not worth a message: the changelog says the same. */
export async function initWhatsNew() {
  try {
    const { unseen, latest } = await commands.whatsNew();
    whatsNew.unseen = unseen;
    whatsNew.latest = latest;
  } catch (e) {
    console.warn("what's new", e);
  }
}

/** Opens what was not seen yet. */
export function offerWhatsNew() {
  if (whatsNew.unseen.length > 0) whatsNew.shown = whatsNew.unseen;
}

/** Opens those of the last update again; read again, as the language may have changed. */
export async function openWhatsNew() {
  const { latest } = await commands.whatsNew();
  whatsNew.latest = latest;
  whatsNew.shown = latest;
}

/** Closed by the user: not shown by itself again. */
export function closeWhatsNew() {
  whatsNew.shown = [];
  if (whatsNew.unseen.length === 0) return;
  whatsNew.unseen = [];
  commands.markWhatsNewSeen().catch((e) => console.warn("what's new", e));
}

/** Taken away by something else (signed out): still to be seen. */
export function hideWhatsNew() {
  whatsNew.shown = [];
}
