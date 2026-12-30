<!-- Folder of the library tree (#469): its row with its menu, renamed and deleted in place, and its
     playlists. The whole of it is where a playlist can be dropped. -->
<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import type { PlaylistFolder } from "../lib/ipc";
  import type { FolderDrag } from "../lib/folderDrag.svelte";
  import { deleteFolder, renameFolder } from "../lib/stores/folders.svelte";
  import { toggleFolder } from "../lib/stores/libraryTree.svelte";
  import type { MenuEntry } from "../lib/stores/menu.svelte";
  import { current as currentRoute, leaveDeleted, replace } from "../lib/stores/nav.svelte";
  import { t } from "../lib/i18n.svelte";
  import BranchToggle from "./BranchToggle.svelte";
  import FolderNameField from "./FolderNameField.svelte";
  import SidebarRow from "./SidebarRow.svelte";

  let {
    folder,
    open,
    active,
    current,
    drag,
    ondeleted,
    children,
  }: {
    folder: PlaylistFolder;
    open: boolean;
    active: boolean;
    current: boolean;
    drag: FolderDrag;
    /** The folder is gone, and the focus with it. */
    ondeleted: () => void;
    /** Its playlists. */
    children: Snippet;
  } = $props();

  let editing = $state<"name" | "delete" | null>(null);
  let deleting = $state(false);
  let row = $state<SidebarRow>();
  let cancelButton = $state<HTMLButtonElement>();

  const listId = $derived(`library-tree-${folder.id}`);

  export function focus() {
    row?.focus();
  }

  function menu(): MenuEntry[] {
    return [
      { label: t.menu.open, icon: "folder", action: show },
      { label: t.library.folders.rename, icon: "edit", action: () => (editing = "name") },
      "separator",
      { label: t.library.folders.delete, icon: "remove", action: askDelete },
    ];
  }

  function show() {
    replace({ name: "folder", id: folder.id });
  }

  async function stopEditing(focused: boolean) {
    editing = null;
    await tick();
    if (focused) focus();
  }

  async function askDelete() {
    editing = "delete";
    await tick();
    cancelButton?.focus();
  }

  async function remove() {
    if (deleting) return;
    const { id } = folder;
    deleting = true;
    const deleted = await deleteFolder(id);
    deleting = false;
    if (!deleted) {
      // The button that had the focus was disabled meanwhile.
      await tick();
      if (document.activeElement === document.body) cancelButton?.focus();
      return;
    }
    ondeleted();
    const route = currentRoute();
    if (route.name === "folder" && route.id === id) leaveDeleted();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    void stopEditing(true);
  }
</script>

<li
  ondragover={(e) => {
    // No row to show as the target while its name is typed.
    if (editing !== "name") drag.dragover(e, folder.id);
  }}
  ondragleave={(e) => drag.dragleave(e, folder.id)}
  ondrop={(e) => drag.drop(e)}
>
  {#if editing === "name"}
    <FolderNameField
      name={folder.name}
      onsave={(name) => renameFolder(folder.id, name)}
      onclose={stopEditing}
    />
  {:else}
    <SidebarRow
      bind:this={row}
      label={folder.name}
      {active}
      {current}
      icon="folder"
      level={2}
      onclick={show}
      {menu}
      dropTarget={drag.target === folder.id}
    >
      {#snippet actions()}
        <BranchToggle
          name={folder.name}
          {open}
          controls={listId}
          onclick={() => toggleFolder(folder.id)}
        />
      {/snippet}
    </SidebarRow>
  {/if}
  {#if editing === "delete"}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="confirm" onkeydown={onKeydown}>
      <span role="alert">{t.library.folders.deleteConfirm}</span>
      <div class="buttons">
        <button class="danger" onclick={remove} disabled={deleting}>
          {t.library.folders.deleteYes}
        </button>
        <button onclick={() => stopEditing(true)} disabled={deleting} bind:this={cancelButton}>
          {t.library.folders.cancel}
        </button>
      </div>
    </div>
  {/if}
  {#if open}
    <ul id={listId} aria-label={folder.name}>{@render children()}</ul>
  {/if}
</li>

<style>
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 12px 8px 36px;
    font-size: 12px;
    color: var(--text);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    padding: 4px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    color: var(--text-muted);
  }

  button:hover:not(:disabled) {
    color: var(--text);
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .danger,
  .danger:hover:not(:disabled) {
    border-color: var(--danger);
    color: var(--danger);
  }
</style>
