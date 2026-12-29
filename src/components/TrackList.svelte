<script lang="ts">
  import { commands, type AlbumSummary, type PlaySource, type Track } from "../lib/ipc";
  import { sameArtists } from "../lib/format";
  import { player } from "../lib/stores/player.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import TrackRow from "./TrackRow.svelte";
  import { tick, untrack } from "svelte";
  import { keyboardMove, Reorder } from "../lib/reorder.svelte";
  import { platform } from "../lib/platform.svelte";
  import { selection, type SelectionList } from "../lib/stores/selection.svelte";
  import { selectionMenu } from "../lib/selectionActions";
  import { rowKeys } from "../lib/trackOrder";
  import { CHUNK, chunkCount, chunkOf, RowWindow, WHOLE_UP_TO } from "../lib/rowWindow.svelte";
  import { menu } from "../lib/stores/menu.svelte";
  import type { TrackId } from "../lib/ipc";

  let {
    tracks,
    numbering = "none",
    positions,
    album,
    onRemoveFromPlaylist,
    source,
    highlight,
    onMove,
    notes,
    onRemoveSelected,
    context,
    view,
  }: {
    /** Playback context: playing a track queues the whole list, in this order. */
    tracks: Track[];
    /** Origin of the list, shown in "Played from" (gitea#124). */
    source?: PlaySource;
    numbering?: "none" | "index";
    /** Numbers to display (original position of a sorted or filtered list), otherwise 1, 2, 3… */
    positions?: number[];
    /** The list is this album's page: its rows leave out what the header already says (cover,
     *  album, artists of the album, hi-res when every track is). */
    album?: Pick<AlbumSummary, "artists" | "hires">;
    /** List of one of your playlists: "Remove from this playlist" on every track. */
    onRemoveFromPlaylist?: (index: number) => void;
    /** Track highlighted and brought into view (pasted link, gitea#203). */
    highlight?: number;
    /**
     * Reorderable list (your playlist, neither sorted nor filtered, gitea#201): drag and drop,
     * Alt+↑ / Alt+↓, "Move up / Move down". `to` = final position; `true` if the
     * move took place.
     */
    onMove?: (from: number, to: number) => Promise<boolean>;
    /** Note specific to each row (`TrackRow` › `note`), in the order of `tracks`. */
    notes?: string[];
    /** One of your playlists: "Remove from the playlist" on multiple selection (gitea#332). */
    onRemoveSelected?: (ids: ReadonlySet<TrackId>) => Promise<void>;
    /**
     * Context of a click on track `index` when the displayed list is only a part
     * (filter, gitea#496); without it, the displayed list.
     */
    context?: (index: number) => { ids: TrackId[]; start: number };
    /** Sort and filter applied to the list: another value shows it from its first rows (#307). */
    view?: string;
  } = $props();

  // Multiple selection (gitea#332): the list registers while it is mounted; leaving it
  // (page change) empties its selection.
  const handle: SelectionList = {
    tracks: () => tracks,
    get removeFromPlaylist() {
      return onRemoveSelected;
    },
  };

  $effect(() => {
    selection.register(handle);
    return () => selection.unregister(handle);
  });

  // Filter or reload: tracks that are no longer displayed leave the selection.
  $effect(() => {
    const ids = tracks.map((t) => t.id);
    untrack(() => selection.prune(handle, ids));
  });

  // Only changes at the start and end of a selection: the rows are not redrawn on
  // every checked track.
  const selecting = $derived(selection.owner === handle && selection.count > 0);

  function select(id: TrackId, how: "toggle" | "extend") {
    if (how === "extend") selection.extend(handle, id);
    else selection.toggle(handle, id);
  }

  // Guests and compilations: the artists of a track are shown when they are not the album's.
  const showArtists = (track: Track) => !album || !sameArtists(track.artists, album.artists);
  const showHires = $derived(!album?.hires || tracks.some((t) => !t.hires));

  let list = $state<HTMLElement>();
  const reorder = new Reorder((from, to) => move(from, to));

  async function move(from: number, to: number, focusButton?: number) {
    if (!onMove || !(await onMove(from, to)) || focusButton === undefined) return;
    // The focus follows the row moved with the keyboard.
    await tick();
    const row = list?.children[chunkOf(to)]?.children[to % CHUNK];
    row?.querySelectorAll<HTMLElement>("button")[focusButton]?.focus();
  }

  function onKeydown(e: KeyboardEvent, i: number) {
    const to = keyboardMove(e, i, tracks.length);
    if (to === null) return;
    const buttons = Array.from((e.currentTarget as HTMLElement).querySelectorAll("button"));
    move(i, to, Math.max(0, buttons.indexOf(document.activeElement as HTMLButtonElement)));
  }

  // Rendering by chunks (`rowWindow.svelte.ts`). Playback, selection and drag keep the whole list.
  // Up to `WHOLE_UP_TO` tracks, the first rows go out right away and the rest follows task after
  // task, which leaves the browser paint between two steps (gitea#181): in one block, the page
  // stayed empty for nearly a second with 500 tracks on the phone. Past that, only the rows around
  // the screen exist (#345).
  const FIRST_ROWS = 40;
  const ROWS_PER_STEP = 80;
  // Back to the first rows only for another list, sort or filter (#307): an edit or a refresh keeps
  // the rows already there, otherwise the page shortens and loses its scroll position. A derived
  // rather than an effect, which would run after the whole new list was rendered in one block.
  const shownAs = $derived(JSON.stringify([source ?? null, view ?? null]));
  let rendered = $derived.by(() => {
    void shownAs;
    return FIRST_ROWS;
  });
  const keys = $derived(rowKeys(tracks));
  // Once past `WHOLE_UP_TO`, a list that a removal shortens stays as it is shown: starting again
  // from the first rows, the page would lose its scroll position (#460).
  let windowed = $derived.by(() => {
    void shownAs;
    return false;
  });
  $effect.pre(() => {
    if (!windowed && tracks.length > WHOLE_UP_TO) windowed = true;
  });
  const whole = $derived(!windowed && tracks.length <= WHOLE_UP_TO);
  const chunks = $derived(chunkCount(whole ? Math.min(tracks.length, rendered) : tracks.length));

  $effect(() => {
    if (!whole || rendered >= tracks.length) return;
    const timer = setTimeout(() => (rendered += ROWS_PER_STEP), 0);
    return () => clearTimeout(timer);
  });

  // Far from the screen, a chunk stays while it holds the focus or the row of the open menu.
  const rows = new RowWindow((chunk) => {
    const el = list?.children[chunk];
    return !!el && (el.contains(document.activeElement) || el.contains(menu.open?.owner ?? null));
  });
  const highlighted = $derived(
    highlight === undefined ? -1 : chunkOf(tracks.findIndex((t) => t.id === highlight)),
  );
  const isShown = (chunk: number) =>
    whole ||
    rows.has(chunk) ||
    chunk === highlighted ||
    (reorder.from !== null && chunk === chunkOf(reorder.from));

  // Another sort or filter: the chunks shown so far, maybe thousands of rows further down, say
  // nothing of the new list, which would first appear empty.
  $effect.pre(() => {
    void shownAs;
    rows.restart();
  });

  $effect(() => {
    void shownAs;
    if (whole || !list) return;
    return rows.follow(list, tracks.length);
  });

  async function play(index: number) {
    const { ids, start } = context?.(index) ?? { ids: tracks.map((t) => t.id), start: index };
    try {
      // A track picked in a list keeps the current shuffle mode (gitea#526).
      await commands.playTracks(ids, start, null, source ?? null);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
</script>

{#snippet row(track: Track, i: number)}
  <TrackRow
    {track}
    number={numbering === "index" ? (positions?.[i] ?? i + 1) : undefined}
    compact={!!album}
    showCover={!album}
    showArtists={showArtists(track)}
    {showHires}
    active={player.currentTrackId === track.id}
    highlighted={highlight === track.id}
    laterButton={source?.kind === "later"}
    note={notes?.[i]}
    place={whole ? undefined : { index: i + 1, of: tracks.length }}
    selected={selection.isSelected(handle, track.id)}
    {selecting}
    onSelect={(how) => select(track.id, how)}
    {selectionMenu}
    onPlay={() => play(i)}
    onRemoveFromPlaylist={onRemoveFromPlaylist && (() => onRemoveFromPlaylist(i))}
    onMoveUp={onMove && i > 0 ? () => move(i, i - 1) : undefined}
    onMoveDown={onMove && i < tracks.length - 1 ? () => move(i, i + 1) : undefined}
  />
{/snippet}

<div role="list" bind:this={list} ondragleave={onMove && ((e) => reorder.dragleave(e, list))}>
  {#each { length: chunks }, chunk}
    {@const first = chunk * CHUNK}
    {@const slice = tracks.slice(first, first + CHUNK)}
    {@const shown = isShown(chunk)}
    <div role="presentation" style:height={shown ? undefined : rows.height(chunk, slice.length)}>
      {#if shown}
        {#each slice as track, j (keys[first + j])}
          {@const i = first + j}
          {#if onMove}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="track-item"
              class:dragging={reorder.from === i}
              class:drop-before={reorder.marker(i)}
              class:drop-after={i === tracks.length - 1 && reorder.marker(i + 1)}
              draggable={platform.mobile ? undefined : "true"}
              ondragstart={(e) => reorder.dragstart(e, i)}
              ondragover={(e) => reorder.dragover(e, i)}
              ondrop={(e) => reorder.drop(e)}
              ondragend={() => reorder.end()}
              onkeydown={(e) => onKeydown(e, i)}
            >
              {@render row(track, i)}
            </div>
          {:else}
            {@render row(track, i)}
          {/if}
        {/each}
      {/if}
    </div>
  {/each}
</div>

<style>
  .track-item {
    position: relative;
    cursor: grab;
  }

  .track-item :global(img) {
    -webkit-user-drag: none;
  }

  .track-item.dragging {
    opacity: 0.4;
  }

  .track-item.drop-before::before,
  .track-item.drop-after::after {
    content: "";
    position: absolute;
    z-index: 1;
    left: 6px;
    right: 6px;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    pointer-events: none;
  }

  .track-item.drop-before::before {
    top: -1px;
  }

  .track-item.drop-after::after {
    bottom: -1px;
  }

  /* Android: no HTML5 drag (it would get in the way of the long press), "Move up / Move
     down" go through the menu. */
  :global(:root[data-platform="android"]) .track-item {
    cursor: auto;
  }
</style>
