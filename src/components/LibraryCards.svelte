<!-- Library › Albums, Artists, Playlists: filter and sort bar, then the cards. Mounted again on
     each tab, which starts with an empty filter and its own remembered sort. -->
<script lang="ts">
  import type { MediaItem } from "../lib/ipc";
  import {
    CARD_LISTS,
    cardDurations,
    filterCards,
    sortCards,
    type CardTab,
  } from "../lib/cardOrder";
  import { matcher, normalize, type TrackSort } from "../lib/trackOrder";
  import { folders, rootPlaylists } from "../lib/stores/folders.svelte";
  import { library } from "../lib/stores/library.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { listSort, saveListSort } from "../lib/stores/ui.svelte";
  import { t } from "../lib/i18n.svelte";
  import CardGrid from "./CardGrid.svelte";
  import FolderCards from "./FolderCards.svelte";
  import TrackTools from "./TrackTools.svelte";

  let { tab }: { tab: CardTab } = $props();

  const spec = $derived(CARD_LISTS[tab]);

  let query = $state("");
  // svelte-ignore state_referenced_locally
  let sort = $state<TrackSort>(listSort(spec.list, spec.sort));

  function setSort(next: TrackSort) {
    sort = next;
    saveListSort(spec.list, next).catch((e) => pushToast({ level: "error", message: String(e) }));
  }

  const playlists = $derived(library.playlists.items ?? []);
  const filtering = $derived(query.trim() !== "");

  const all = $derived.by((): MediaItem[] => {
    switch (tab) {
      case "albums":
        return (library.albums.items ?? []).map((a) => ({ kind: "album", ...a }));
      case "artists":
        return (library.artists.items ?? []).map((a) => ({ kind: "artist", ...a }));
      case "playlists":
        return playlists.map((p) => ({ kind: "playlist", ...p }));
    }
  });
  // Playlists filed in a folder only appear in their folder (gitea#331), except when looking for
  // one by its name.
  const listed = $derived.by(() => {
    if (tab !== "playlists" || filtering) return all;
    const root = new Set(rootPlaylists(playlists).map((p) => p.uuid));
    return all.filter((p) => p.kind === "playlist" && root.has(p.uuid));
  });
  const sorted = $derived(sortCards(listed, sort));
  const shown = $derived(filterCards(sorted, query));

  const allFolders = $derived(tab === "playlists" ? (folders.items ?? []) : []);
  const shownFolders = $derived.by(() => {
    const matches = matcher(query);
    return matches ? allFolders.filter((f) => matches(normalize(f.name))) : allFolders;
  });
</script>

{#if all.length > 0}
  <TrackTools
    bind:query
    bind:sort={() => sort, setSort}
    keys={spec.keys}
    labels={t.library.cards.sort[tab]}
    placeholder={t.library.cards.filter[tab]}
    count={t.library.cards.count(
      shownFolders.length + shown.length,
      allFolders.length + all.length,
    )}
  />
{/if}
{#if filtering && shown.length === 0 && shownFolders.length === 0}
  <p class="muted">{t.library.cards.noMatch(query.trim())}</p>
{:else}
  <FolderCards items={shownFolders} {playlists} />
  <CardGrid items={shown} notes={sort.key === "duration" ? cardDurations(shown) : undefined} />
{/if}

<style>
  .muted {
    margin: 0 10px;
    color: var(--text-muted);
  }
</style>
