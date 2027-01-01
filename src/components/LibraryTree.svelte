<!-- Library tree of the sidebar (#469): the tabs of the library, and under Playlists the folders,
     then the playlists outside any folder. Nested lists rather than `role="tree"`, which would need
     its own arrow keys. -->
<script lang="ts" module>
  /** For the button that opens the tree (`aria-controls`). */
  export const TREE_ID = "library-tree";
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import type { MediaItem } from "../lib/ipc";
  import { cardMenu, cardPin } from "../lib/cardMenu";
  import { CARD_LISTS, sortCards } from "../lib/cardOrder";
  import { FolderDrag } from "../lib/folderDrag.svelte";
  import { folderRow, playlistRow, tabRow } from "../lib/libraryTree";
  import { pinDrag } from "../lib/pinDrag.svelte";
  import {
    createFolder,
    folderOf,
    folderPicker,
    folderPlaylists,
    folders,
    rootPlaylists,
  } from "../lib/stores/folders.svelte";
  import { library } from "../lib/stores/library.svelte";
  import { loadLibraryTree, toggleBranch } from "../lib/stores/libraryTree.svelte";
  import { LIBRARY_TABS, replace } from "../lib/stores/nav.svelte";
  import { listSort, ui } from "../lib/stores/ui.svelte";
  import { t } from "../lib/i18n.svelte";
  import BranchToggle from "./BranchToggle.svelte";
  import FolderNameField from "./FolderNameField.svelte";
  import Icon from "./Icon.svelte";
  import LibraryTreeFolder from "./LibraryTreeFolder.svelte";
  import SidebarRow from "./SidebarRow.svelte";

  let {
    shown,
    current,
  }: {
    /** Row of the page shown (`shownRow`). */
    shown: string | null;
    /** It says so to screen readers, unless a pin does. */
    current: boolean;
  } = $props();

  const PLAYLISTS_ID = "library-tree-playlists";

  const tree = $derived(ui.settings.libraryTree);

  // The order of the page, with its remembered sort.
  const playlists = $derived.by(() => {
    const { list, sort } = CARD_LISTS.playlists;
    const all = (library.playlists.items ?? []).map((p) => ({ kind: "playlist" as const, ...p }));
    return sortCards(all, listSort(list, sort)).filter((item) => item.kind === "playlist");
  });

  $effect(() => {
    void tree.playlists;
    untrack(loadLibraryTree);
  });

  const drag = new FolderDrag();

  /** Rows on screen, by their name in `libraryTree.ts`. */
  const rows = $state<Record<string, { focus: () => void } | null>>({});

  async function focusRow(...wanted: string[]) {
    await tick();
    rows[wanted.find((row) => rows[row]) ?? ""]?.focus();
  }

  let creating = $state(false);
  let created: string | null = null;
  let newButton = $state<HTMLButtonElement>();

  function newFolder() {
    if (!tree.playlists) toggleBranch("playlists");
    created = null;
    creating = true;
  }

  async function create(name: string): Promise<boolean> {
    created = (await createFolder(name, []))?.id ?? null;
    return created !== null;
  }

  function closeNew(focused: boolean) {
    creating = false;
    if (!focused) return;
    if (created) void focusRow(folderRow(created));
    else newButton?.focus();
  }

  // "Move to folder…" gives the focus back to the row it was opened from, gone once the playlist has
  // moved: to its new one then, or its folder's.
  let list = $state<HTMLElement>();
  $effect(() => {
    const uuid = folderPicker.request?.uuids[0];
    if (!uuid || !list?.contains(document.activeElement)) return;
    return () =>
      setTimeout(() => {
        if (document.activeElement !== document.body) return;
        void focusRow(playlistRow(uuid), folderRow(folderOf(uuid)?.id ?? ""));
      });
  });

  /** To a folder of the tree or to the pins (#505): where it is dropped decides. */
  function onDragstart(e: DragEvent, playlist: MediaItem & { kind: "playlist" }) {
    drag.dragstart(e, playlist.uuid);
    const pin = cardPin(playlist);
    if (pin) pinDrag.dragstart(e, pin);
  }

  const isShown = (row: string) => ({ active: shown === row, current: current && shown === row });
</script>

<!-- A dragged row that a refresh takes away never says that its drag is over. -->
<svelte:window ondragstartcapture={() => drag.end()} />

<ul id={TREE_ID} class="library-tree" aria-label={t.library.title} bind:this={list}>
  {#each LIBRARY_TABS as tab (tab)}
    <li>
      {#if tab === "playlists"}
        <SidebarRow
          bind:this={rows[tabRow(tab)]}
          label={t.library.tabs[tab]}
          {...isShown(tabRow(tab))}
          level={1}
          onclick={() => replace({ name: "library", tab })}
          dropTarget={drag.target === null}
          ondragover={(e) => drag.dragover(e, null)}
          ondragleave={(e) => drag.dragleave(e, null)}
          ondrop={(e) => drag.drop(e)}
        >
          {#snippet actions()}
            <button
              class="nav-action new-folder"
              bind:this={newButton}
              onclick={newFolder}
              title={t.library.folders.newFolder}
              aria-label={t.library.folders.newFolder}
            >
              <Icon name="add" size={14} />
            </button>
            <BranchToggle
              name={t.library.tabs.playlists}
              open={tree.playlists}
              controls={PLAYLISTS_ID}
              onclick={() => {
                creating = false;
                toggleBranch("playlists");
              }}
            />
          {/snippet}
        </SidebarRow>
      {:else}
        <SidebarRow
          label={t.library.tabs[tab]}
          {...isShown(tabRow(tab))}
          level={1}
          onclick={() => replace({ name: "library", tab })}
        />
      {/if}
      {#if tab === "playlists" && tree.playlists}{@render playlistBranch()}{/if}
    </li>
  {/each}
</ul>

{#snippet playlistBranch()}
  <ul id={PLAYLISTS_ID} aria-label={t.library.tabs.playlists}>
    {#if creating}
      <li><FolderNameField onsave={create} onclose={closeNew} /></li>
    {/if}
    {#if library.playlists.items}
      {#each folders.items ?? [] as folder (folder.id)}
        <LibraryTreeFolder
          bind:this={rows[folderRow(folder.id)]}
          {folder}
          open={tree.folders.includes(folder.id)}
          {...isShown(folderRow(folder.id))}
          {drag}
          ondeleted={() => focusRow(tabRow("playlists"))}
        >
          {#each folderPlaylists(folder, playlists) as playlist (playlist.uuid)}
            {@render playlistItem(playlist, 3)}
          {:else}
            <li class="note" style:--level={3}>{t.library.folders.count(0)}</li>
          {/each}
        </LibraryTreeFolder>
      {/each}
      {#each rootPlaylists(playlists) as playlist (playlist.uuid)}
        {@render playlistItem(playlist, 2)}
      {:else}
        {#if !folders.items?.length}
          <li class="note" style:--level={2}>{t.library.folders.count(0)}</li>
        {/if}
      {/each}
    {:else if library.playlists.error}
      <li>
        <button class="note retry" title={library.playlists.error} onclick={loadLibraryTree}>
          {t.library.tree.failed}
        </button>
      </li>
    {:else}
      <li class="note loading" style:--level={2}>{t.common.loading}</li>
    {/if}
  </ul>
{/snippet}

{#snippet playlistItem(playlist: MediaItem & { kind: "playlist" }, level: number)}
  <li
    class:dragging={drag.uuid === playlist.uuid}
    draggable="true"
    ondragstart={(e) => onDragstart(e, playlist)}
    ondragend={() => {
      drag.end();
      pinDrag.end();
    }}
  >
    <SidebarRow
      bind:this={rows[playlistRow(playlist.uuid)]}
      label={playlist.title}
      {...isShown(playlistRow(playlist.uuid))}
      {level}
      onclick={() => replace({ name: "playlist", uuid: playlist.uuid })}
      menu={() => cardMenu(playlist, replace)}
    />
  </li>
{/snippet}

<style>
  .library-tree,
  .library-tree :global(ul) {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .library-tree :global(li) {
    flex: none;
    min-width: 0;
  }

  .library-tree :global(li > ul) {
    margin-top: 2px;
  }

  .dragging {
    opacity: 0.4;
  }

  .note {
    padding: 6px 12px 6px calc(12px + var(--level, 2) * 12px);
    font-size: 12px;
    text-align: left;
    color: var(--text-muted);
  }

  .retry {
    width: 100%;
    border-radius: var(--radius);
  }

  /* Like the rows: the list would cut a ring around it. */
  .retry:focus-visible {
    outline-offset: -2px;
  }

  .retry:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  /* The saved copy arrives within a few milliseconds: no flicker before it (gitea#181). */
  .loading {
    animation: late 0.3s step-end;
  }

  @keyframes late {
    from {
      visibility: hidden;
    }
  }
</style>
