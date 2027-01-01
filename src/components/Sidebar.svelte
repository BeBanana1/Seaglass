<script lang="ts">
  import { tick } from "svelte";
  import type { AlbumRef, Pin } from "../lib/ipc";
  import { current, replace, type Route } from "../lib/stores/nav.svelte";
  import { movePin, pinKey, togglePin, ui } from "../lib/stores/ui.svelte";
  import { pinDrag } from "../lib/pinDrag.svelte";
  import { pinLabel, pinRoute, pinTab } from "../lib/pins";
  import { keyboardMove } from "../lib/reorder.svelte";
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
  const pins = $derived(ui.settings.pins);
  const pinCurrent = $derived(pins.some(pinActive));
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

  let announce = $state("");

  /** Alt+↑ / Alt+↓, for those who do not drag (#505). */
  async function onPinKeydown(e: KeyboardEvent, pin: Pin, i: number) {
    const to = keyboardMove(e, i, pins.length);
    if (to === null) return;
    const focused = document.activeElement;
    try {
      await movePin(pin, to < i ? -1 : 1);
    } catch (error) {
      pushToast({ level: "error", message: String(error) });
      return;
    }
    await tick();
    const at = pins.findIndex((p) => pinKey(p) === pinKey(pin));
    // Unpinned meanwhile.
    if (at < 0) return;
    // A row that changes place in the page loses the focus.
    if (document.activeElement === document.body) (focused as HTMLElement | null)?.focus();
    announce = t.views.homeEditor.moved(pinLabel(pin), at + 1, pins.length);
  }

  const pinRows = (e: DragEvent) => (e.currentTarget as HTMLElement).querySelectorAll(".pin");
</script>

<!-- In case `dragend` was missed: a playlist dropped on a folder can leave the page before it. -->
<svelte:window ondragstartcapture={() => pinDrag.end()} ondrop={() => pinDrag.end()} />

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
  {#if pins.length > 0 || pinDrag.pin}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="list pins"
      ondragover={(e) => pinDrag.dragover(e, pinRows(e))}
      ondragleave={(e) => pinDrag.dragleave(e)}
      ondrop={(e) => pinDrag.drop(e)}
    >
      <span class="pins-title" title={t.player.reorderHint}>{t.library.pinned}</span>
      {#if pins.length > 0}
        <ul aria-label={t.library.pinned}>
          {#each pins as pin, i (pinKey(pin))}
            <li
              class="pin"
              class:dragging={pinDrag.from === i}
              class:drop-before={pinDrag.marker(i)}
              class:drop-after={i === pins.length - 1 && pinDrag.marker(i + 1)}
              draggable={pins.length > 1 ? "true" : undefined}
              ondragstart={(e) => pinDrag.dragstart(e, pin)}
              ondragend={() => pinDrag.end()}
            >
              <SidebarRow
                label={pinLabel(pin)}
                active={pinActive(pin)}
                onclick={() => replace(pinRoute(pin))}
                onkeydown={(e) => onPinKeydown(e, pin, i)}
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
            </li>
          {/each}
        </ul>
      {:else}
        <div class="pin-drop">
          <SidebarRow
            label={t.library.dropToPin}
            active={false}
            dropTarget={pinDrag.slot !== null}
          />
        </div>
      {/if}
    </div>
  {/if}
  {#if coverAlbum}<SidebarCover album={coverAlbum} {onOpenNowPlaying} />{/if}
  <p class="sr-only" aria-live="polite">{announce}</p>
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
  .list,
  .pins ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .list {
    flex: 1 1 0;
    min-height: 0;
    max-height: max-content;
    overflow-y: auto;
  }

  .pins {
    margin-top: 14px;
    /* For the insertion marker under the last one, which the list would cut. */
    padding-bottom: 2px;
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

  .pins ul {
    flex: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .pin {
    min-width: 0;
  }

  /* Only with the marker: on every row, their text loses its subpixel smoothing. */
  .pin.drop-before,
  .pin.drop-after {
    position: relative;
  }

  .pin.dragging {
    opacity: 0.4;
  }

  /* Where the pin goes, as in the queue (`QueueList`). Between the rows, with a ring of the page's
     color: the row of the page shown has the accent background in some themes. */
  .pin.drop-before::before,
  .pin.drop-after::after {
    content: "";
    position: absolute;
    left: 6px;
    right: 6px;
    z-index: 1;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--bg);
    pointer-events: none;
  }

  .pin.drop-before::before {
    top: -2px;
  }

  .pin.drop-after::after {
    bottom: -2px;
  }

  .pin-drop > :global(.nav-row:not(.drop-target)) {
    outline: 1px dashed currentColor;
    outline-offset: -1px;
  }

  .pin-remove {
    visibility: hidden;
  }

  :global(.nav-row:hover > .pin-remove),
  .pin-remove:focus-visible {
    visibility: visible;
  }
</style>
