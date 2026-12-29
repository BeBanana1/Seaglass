// Android Back: closes what is on top (menu, dialog, "Now playing"), leaves the search in a
// list, goes back to the previous page, then to the home page (gitea#240): only Back on the home
// page leaves the app.

import type { Shell } from "./shell.svelte";
import { canDismissDialog, dismissDialog } from "../lib/modal";
import { ui } from "../lib/stores/ui.svelte";
import { closeMenu, menu } from "../lib/stores/menu.svelte";
import { exitListSearch, listSearch } from "../lib/stores/listSearch.svelte";
import { selection } from "../lib/stores/selection.svelte";
import { back, canGoBack, current, replace } from "../lib/stores/nav.svelte";

export function canClose(shell: Shell): boolean {
  return (
    !!menu.open ||
    canDismissDialog() ||
    shell.driveOpen ||
    shell.nowPlayingOpen ||
    selection.count > 0 ||
    listSearch.active ||
    canGoBack() ||
    (shell.signedIn && current().name !== "home")
  );
}

export function closeTop(shell: Shell) {
  if (menu.open) closeMenu();
  // Every dialog, the last opened first (#416).
  else if (canDismissDialog()) dismissDialog();
  // Lyrics or queue in full screen (gitea#173): Back first returns to "Now playing".
  else if (shell.nowPlayingOpen && ui.nowPlayingPanel) ui.nowPlayingPanel = null;
  else if (shell.nowPlayingOpen) shell.closeNowPlaying();
  // Under "Now playing" when both are open.
  else if (shell.driveOpen) shell.driveOpen = false;
  // Multiple selection (gitea#332): Back clears it before leaving the page.
  else if (selection.count > 0) selection.clear();
  else if (listSearch.active) exitListSearch();
  else if (canGoBack()) back();
  else replace({ name: "home" });
}
