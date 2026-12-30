// Library tree of the sidebar (#469): what is open, remembered in the settings, and what it reads.

import type { LibraryTree } from "../ipc";
import { toggledFolders } from "../libraryTree";
import { folders, loadFolders } from "./folders.svelte";
import { loadLibrary } from "./library.svelte";
import { pushToast } from "./toasts.svelte";
import { setLibraryTree, ui } from "./ui.svelte";

function save(change: Partial<LibraryTree>) {
  setLibraryTree({ ...ui.settings.libraryTree, ...change }).catch((e) =>
    pushToast({ level: "error", message: String(e) }),
  );
}

/** Opens or closes the tree (`open`) or its playlists. */
export function toggleBranch(branch: "open" | "playlists") {
  save({ [branch]: !ui.settings.libraryTree[branch] });
}

export function toggleFolder(id: string) {
  save({ folders: toggledFolders(ui.settings.libraryTree.folders, id, folders.items) });
}

/** Reads the playlists and their folders, only for a tree that shows them. Without a message: an
 *  error shows in the tree, or leaves the saved copy there. */
export function loadLibraryTree() {
  const { open, playlists } = ui.settings.libraryTree;
  if (!open || !playlists) return;
  void loadLibrary("playlists", false, true);
  void loadFolders();
}
