// Filing a playlist by HTML5 drag and drop in the library tree (#469). Not `Reorder`: what counts is
// the folder under the pointer, not a place in a list. Nothing here scrolls the tree near its edges:
// the browser does it by itself during a drag.

import { folderOf, movePlaylists } from "./stores/folders.svelte";

export class FolderDrag {
  /** Playlist being dragged. */
  uuid = $state<string | null>(null);
  /** Folder it would go to, `null` for none; `undefined` where a drop changes nothing. */
  target = $state<string | null | undefined>(undefined);

  dragstart(e: DragEvent, uuid: string) {
    this.uuid = uuid;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", "");
    }
  }

  dragover(e: DragEvent, folderId: string | null) {
    if (this.uuid === null) return;
    if ((folderOf(this.uuid)?.id ?? null) === folderId) {
      this.target = undefined;
      return;
    }
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    this.target = folderId;
  }

  /** `folderId`: the target left. Another one may already have taken its place. */
  dragleave(e: DragEvent, folderId: string | null) {
    const left = e.currentTarget as HTMLElement;
    if (this.target === folderId && !left.contains(e.relatedTarget as Node | null)) {
      this.target = undefined;
    }
  }

  drop(e: DragEvent) {
    const { uuid, target } = this;
    this.end();
    if (uuid === null || target === undefined) return;
    e.preventDefault();
    void movePlaylists([uuid], target);
  }

  end() {
    this.uuid = null;
    this.target = undefined;
  }
}
