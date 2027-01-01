<script lang="ts">
  import type { AlbumRef, Pin } from "../lib/ipc";
  import { current, replace, type Route } from "../lib/stores/nav.svelte";
  import { pinKey, togglePin, ui } from "../lib/stores/ui.svelte";
  import { pinLabel, pinRoute, pinTab } from "../lib/pins";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";
  import { feed } from "../lib/stores/feed.svelte";
  import { shownRow } from "../lib/libraryTree";
  import { folders } from "../lib/stores/folders.svelte";
  import { library } from "../lib/stores/library.svelte";
  import { toggleBranch } from "../lib/stores/libraryTree.svelte";
  import BranchToggle from "./BranchToggle.svelte";
  import Icon from "./Icon.svelte";
  import LibraryTree, { TREE_ID } from "./LibraryTree.svelte";
  import SidebarCover from "./SidebarCover.svelte";
  import SidebarRow from "./SidebarRow.svelte";

  let {
    coverAlbum,
    onOpenNowPlaying,
  }: {
    /** Album whose cover shows at the bottom (#470); `null`: the player bar has it. */
    coverAlbum: AlbumRef | null;
    onOpenNowPlaying: () => void;
  } = $props();

  // The settings and the search are in the header (#466, #467).
  const entries: {
    key: "home" | "feed" | "library";
    route: Route;
    match: Route["name"][];
  }[] = [
    { key: "home", route: { name: "home" }, match: ["home"] },
    { key: "feed", route: { name: "feed" }, match: ["feed"] },
    {
      key: "library",
      route: { name: "library", tab: "playlists" },
      match: ["library", "stats", "recap", "smart", "customSmart", "folder"],
    },
  ];

  const route = $derived(current());
  const tree = $derived(ui.settings.libraryTree);
  // `aria-current` goes to one row only: the pin of the page shown (#113), otherwise its row in the
  // tree, otherwise the entry.
  const pinCurrent = $derived(ui.settings.pins.some(pinActive));
  const treeRow = $derived(shownRow(route, tree, library.playlists.items, folders.items));

  function pinActive(pin: Pin): boolean {
    const r = route;
    switch (pin.kind) {
      case "playlist":
        return r.name === "playlist" && r.uuid === pin.uuid;
      case "album":
        return r.name === "album" && r.id === pin.id;
      case "mix":
        return r.name === "mix" && r.id === pin.id;
      case "smart":
        return r.name === "smart" && r.list === pin.list;
      case "customSmart":
        return r.name === "customSmart" && r.id === pin.id;
      default:
        return r.name === "library" && r.tab === pinTab(pin);
    }
  }

  async function unpin(pin: Pin) {
    try {
      await togglePin(pin);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
</script>

<nav class="sidebar-nav">
  {#each entries as entry (entry.key)}
    {@const inTree = entry.key === "library" && treeRow !== null}
    {@const active = entry.match.includes(route.name) && !inTree}
    <SidebarRow
      entry
      icon={entry.key}
      label={t.common.nav[entry.key]}
      {active}
      current={active && !pinCurrent}
      onclick={() => replace(entry.route)}
    >
      {#snippet badge()}
        {#if entry.key === "feed" && feed.unseen > 0}
          <!-- The bare number reads as "Feed 1": a screen reader gets "1 new" instead. -->
          <span class="nav-badge" title={t.views.feed.unseen(feed.unseen)}>
            <span aria-hidden="true">{feed.unseen > 99 ? "99+" : feed.unseen}</span>
            <span class="sr-only">{t.views.feed.unseen(feed.unseen)}</span>
          </span>
        {/if}
      {/snippet}
      {#snippet actions()}
        {#if entry.key === "library"}
          <BranchToggle
            name={t.common.nav.library}
            open={tree.open}
            controls={TREE_ID}
            onclick={() => toggleBranch("open")}
          />
        {/if}
      {/snippet}
    </SidebarRow>
  {/each}
  {#if tree.open}
    <div class="list"><LibraryTree shown={treeRow} current={!pinCurrent} /></div>
  {/if}
  {#if ui.settings.pins.length > 0}
    <div class="list pins">
      <span class="pins-title">{t.library.pinned}</span>
      {#each ui.settings.pins as pin (pinKey(pin))}
        <SidebarRow
          label={pinLabel(pin)}
          active={pinActive(pin)}
          onclick={() => replace(pinRoute(pin))}
        >
          {#snippet actions()}
            <button
              class="nav-action pin-remove"
              onclick={() => unpin(pin)}
              title={t.library.unpin}
              aria-label={t.library.unpinItem(pinLabel(pin))}
            >
              <Icon name="close" size={14} />
            </button>
          {/snippet}
        </SidebarRow>
      {/each}
    </div>
  {/if}
  {#if coverAlbum}<SidebarCover album={coverAlbum} {onOpenNowPlaying} />{/if}
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-sizing: border-box;
    height: 100%;
    padding: 16px 10px;
    border-right: 1px solid var(--border);
  }

  /* Feed news not yet seen (gitea#415). */
  .nav-badge {
    flex: none;
    min-width: 18px;
    padding: 1px 6px;
    box-sizing: border-box;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  /* The library tree (#469) and the pins each scroll on their own: the entries stay in view. When
     both are too long, they get the same height; a short one leaves the rest to the other. */
  .list {
    flex: 1 1 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    max-height: max-content;
    overflow-y: auto;
  }

  .pins {
    margin-top: 14px;
  }

  .pins-title {
    padding: 0 12px 4px;
    font-family: var(--meta-family);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .pin-remove {
    visibility: hidden;
  }

  :global(.nav-row:hover > .pin-remove),
  .pin-remove:focus-visible {
    visibility: visible;
  }
</style>
