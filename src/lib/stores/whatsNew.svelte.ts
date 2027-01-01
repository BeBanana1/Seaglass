// What's new after an update (#515), shown by components/WhatsNew.svelte. The backend says what was
// not seen yet; `App.svelte` opens it once, when nothing else is on screen.

import { commands, type Highlight } from "../ipc";

export const whatsNew = $state<{
  /** Asked for; `App.svelte` may still keep it behind "Now playing". */
  open: boolean;
  /** To show once after the update. */
  unseen: Highlight[];
  /** Those of the last update that had some: Settings › About and the command palette. */
  latest: Highlight[];
  /** "Full changelog" was clicked: Settings › About opens the log, once. */
  changelogAsked: boolean;
}>({ open: false, unseen: [], latest: [], changelogAsked: false });

/** In the dialog, however it was opened: what was not seen yet comes first, as closing it marks
 *  everything as seen. */
export function shownHighlights(): Highlight[] {
  return whatsNew.unseen.length > 0 ? whatsNew.unseen : whatsNew.latest;
}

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

/** The language changed: the texts come from the backend, in the current one. */
export async function translateWhatsNew() {
  if (whatsNew.latest.length === 0) return;
  try {
    const { unseen, latest } = await commands.whatsNew();
    // Closed meanwhile: it stays closed, even if that could not be saved.
    if (whatsNew.unseen.length > 0) whatsNew.unseen = unseen;
    whatsNew.latest = latest;
  } catch (e) {
    console.warn("what's new", e);
  }
}

/** By itself after the update, or on demand. */
export function openWhatsNew() {
  whatsNew.open = shownHighlights().length > 0;
}

/** Closed by the user: not shown by itself again. */
export function closeWhatsNew() {
  whatsNew.open = false;
  if (whatsNew.unseen.length === 0) return;
  whatsNew.unseen = [];
  commands.markWhatsNewSeen().catch((e) => console.warn("what's new", e));
}

/** Taken away by something else (signed out): still to be seen. */
export function hideWhatsNew() {
  whatsNew.open = false;
}
