<!-- Library tree of the sidebar (#469): the tabs of the library, and under Playlists the folders,
     then the playlists outside any folder. Nested lists rather than `role="tree"`, which would need
     its own arrow keys. -->
<script lang="ts" module>
  /** For the button that opens the tree (`aria-controls`). */
  export const TREE_ID = "library-tree";
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import type { PlaylistFolder } from "../lib/ipc";
  import { CARD_LISTS, sortCards } from "../lib/cardOrder";
  import { folderRow, playlistRow, tabRow } from "../lib/libraryTree";
  import { folderPlaylists, folders, rootPlaylists } from "../lib/stores/folders.svelte";
  import { library } from "../lib/stores/library.svelte";
  import { loadLibraryTree, toggleBranch, toggleFolder } from "../lib/stores/libraryTree.svelte";
  import { LIBRARY_TABS, replace } from "../lib/stores/nav.svelte";
  import { listSort, ui } from "../lib/stores/ui.svelte";
  import { t } from "../lib/i18n.svelte";
  import BranchToggle from "./BranchToggle.svelte";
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
  const folderListId = (folder: PlaylistFolder) => `library-tree-${folder.id}`;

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

  const isShown = (row: string) => ({ active: shown === row, current: current && shown === row });
</script>

<ul id={TREE_ID} class="library-tree" aria-label={t.library.title}>
  {#each LIBRARY_TABS as tab (tab)}
    <li>
      <SidebarRow
        label={t.library.tabs[tab]}
        {...isShown(tabRow(tab))}
        level={1}
        onclick={() => replace({ name: "library", tab })}
      >
        {#snippet actions()}
          {#if tab === "playlists"}
            <BranchToggle
              name={t.library.tabs.playlists}
              open={tree.playlists}
              controls={PLAYLISTS_ID}
              onclick={() => toggleBranch("playlists")}
            />
          {/if}
        {/snippet}
      </SidebarRow>
      {#if tab === "playlists" && tree.playlists}{@render playlistBranch()}{/if}
    </li>
  {/each}
</ul>

{#snippet playlistBranch()}
  <ul id={PLAYLISTS_ID} aria-label={t.library.tabs.playlists}>
    {#if library.playlists.items}
      {#each folders.items ?? [] as folder (folder.id)}
        {@const open = tree.folders.includes(folder.id)}
        <li>
          <SidebarRow
            label={folder.name}
            {...isShown(folderRow(folder.id))}
            icon="folder"
            level={2}
            onclick={() => replace({ name: "folder", id: folder.id })}
          >
            {#snippet actions()}
              <BranchToggle
                name={folder.name}
                {open}
                controls={folderListId(folder)}
                onclick={() => toggleFolder(folder.id)}
              />
            {/snippet}
          </SidebarRow>
          {#if open}
            <ul id={folderListId(folder)} aria-label={folder.name}>
              {#each folderPlaylists(folder, playlists) as playlist (playlist.uuid)}
                {@render playlistItem(playlist, 3)}
              {:else}
                <li class="note" style:--level={3}>{t.library.folders.count(0)}</li>
              {/each}
            </ul>
          {/if}
        </li>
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

{#snippet playlistItem(playlist: { uuid: string; title: string }, level: number)}
  <li>
    <SidebarRow
      label={playlist.title}
      {...isShown(playlistRow(playlist.uuid))}
      {level}
      onclick={() => replace({ name: "playlist", uuid: playlist.uuid })}
    />
  </li>
{/snippet}

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    flex: none;
    min-width: 0;
  }

  li > ul {
    margin-top: 2px;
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
