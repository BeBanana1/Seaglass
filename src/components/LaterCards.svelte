<!-- Library › Save for later, below the tracks (#369): the albums and playlists with the filter and
     sort bar of the other tabs, then the artists, which have no duration to be sorted by. -->
<script module lang="ts">
  import type { LaterKind } from "../lib/cardOrder";

  // Kept until the app closes: Back from an album finds the list as it was left.
  let wanted = $state<LaterKind>("all");
</script>

<script lang="ts">
  import type { MediaItem } from "../lib/ipc";
  import {
    cardDurations,
    filterCards,
    LATER_LIST,
    laterKeys,
    laterKind,
    sortCards,
  } from "../lib/cardOrder";
  import type { TrackSort } from "../lib/trackOrder";
  import { listSearch } from "../lib/stores/listSearch.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { listSort, saveListSort } from "../lib/stores/ui.svelte";
  import { t } from "../lib/i18n.svelte";
  import CardGrid from "./CardGrid.svelte";
  import TrackTools from "./TrackTools.svelte";

  /** Everything saved but the tracks, newest first. */
  let { items }: { items: MediaItem[] } = $props();

  const artists = $derived(items.filter((i) => i.kind === "artist"));
  const cards = $derived(items.filter((i) => i.kind !== "artist"));

  const KINDS: LaterKind[] = ["all", "album", "playlist"];
  const mixed = $derived(new Set(cards.map((c) => c.kind)).size > 1);
  const kind = $derived(laterKind(cards, wanted));
  const listed = $derived(kind === "all" ? cards : cards.filter((c) => c.kind === kind));

  let query = $state("");
  let saved = $state<TrackSort>(listSort(LATER_LIST.list, LATER_LIST.sort));
  const keys = $derived(laterKeys(kind));
  // A sort by artist or year waits for the albums: the other kinds are in their usual order.
  const sort = $derived(keys.includes(saved.key) ? saved : LATER_LIST.sort);

  function setSort(next: TrackSort) {
    saved = next;
    saveListSort(LATER_LIST.list, next).catch((e) =>
      pushToast({ level: "error", message: String(e) }),
    );
  }

  const shown = $derived(filterCards(sortCards(listed, sort), query));

  const names = $derived<Record<LaterKind, string>>({
    all: t.library.later.all,
    album: t.library.tabs.albums,
    playlist: t.library.tabs.playlists,
  });
  const placeholder = $derived(
    {
      all: t.library.later.filter,
      album: t.library.cards.filter.albums,
      playlist: t.library.cards.filter.playlists,
    }[kind],
  );
</script>

{#if cards.length > 0}
  <div class="later-head">
    <!-- Android: the title makes room for the results during a search, like the page's. -->
    {#if !listSearch.active}
      <h2>{mixed ? t.library.later.cards : names[kind]}</h2>
    {/if}
    {#if mixed}
      <!-- `tabs`: the themes style these buttons like those of the library. -->
      <div class="tabs kinds" role="group" aria-label={t.library.later.show}>
        {#each KINDS as id (id)}
          <button
            class:active={id === kind}
            aria-pressed={id === kind}
            onclick={() => (wanted = id)}
          >
            {names[id]}
          </button>
        {/each}
      </div>
    {/if}
    <div class="tools">
      <TrackTools
        bind:query
        bind:sort={() => sort, setSort}
        {keys}
        {placeholder}
        count={t.library.cards.count(shown.length, listed.length)}
      />
    </div>
  </div>
  {#if shown.length === 0}
    <p class="muted">{t.library.cards.noMatch(query.trim())}</p>
  {:else}
    <CardGrid items={shown} notes={sort.key === "duration" ? cardDurations(shown) : undefined} />
  {/if}
{/if}
{#if artists.length > 0 && !listSearch.active}
  <CardGrid title={t.library.tabs.artists} items={artists} />
{/if}

<style>
  .later-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 16px;
    margin: 28px 0 12px;
  }

  h2 {
    margin: 0 0 0 10px;
    font-size: 18px;
  }

  .tabs {
    display: flex;
    gap: 6px;
  }

  .tabs button {
    padding: 6px 14px;
    border-radius: 999px;
    font-size: 13px;
    color: var(--text-muted);
    background: var(--bg-raised);
  }

  .tabs button.active {
    color: var(--bg);
    background: var(--text);
  }

  /* Beside the title and the kinds if it fits, otherwise on a row of its own: the filter narrows
     before the sort leaves its side. */
  .tools {
    flex: 1 1 400px;
    min-width: 0;
  }

  .tools :global(.track-tools) {
    flex-wrap: nowrap;
    margin-block: 0;
  }

  .tools :global(.count) {
    white-space: nowrap;
  }

  .muted {
    margin: 0 10px 28px;
    color: var(--text-muted);
  }

  /* Android: the title, the filter and its sort button, then the kinds on their own row. */
  :global(:root[data-platform="android"]) .later-head {
    flex-direction: column;
    align-items: stretch;
  }

  :global(:root[data-platform="android"]) .tools {
    flex: none;
  }

  :global(:root[data-platform="android"]) .kinds {
    order: 1;
    margin: 0 10px;
  }
</style>
