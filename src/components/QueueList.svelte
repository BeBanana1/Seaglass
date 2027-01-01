<script lang="ts">
  // Content of the queue (now playing, manual queue, rest of the context).
  // Shared by the shell's Queue panel and by the "Now playing" view.
  import { commands, type QueuePart, type Track } from "../lib/ipc";
  import { player } from "../lib/stores/player.svelte";
  import { queue } from "../lib/stores/queue.svelte";
  import { remoteControl, sendRemote } from "../lib/stores/remoteControl.svelte";
  import { pushToast, pushUndoToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";
  import { fullTitle } from "../lib/format";
  import Icon from "./Icon.svelte";
  import TrackRow from "./TrackRow.svelte";
  import { eggs } from "../lib/eggs/eggs.svelte";
  import { keyboardMove, Reorder } from "../lib/reorder.svelte";
  import { sameButton, type RowButtons } from "../lib/rowFocus";
  import { suggestionPlaying } from "../lib/suggestions";
  import { touchReorder } from "../lib/touch-reorder";
  import { platform } from "../lib/platform.svelte";
  import { guestOf } from "../lib/stores/jam.svelte";
  import { openPlaylistPicker } from "../lib/stores/playlistPicker.svelte";

  /** `current`: also show the current track (useless if the view already shows it large). */
  let { current = true }: { current?: boolean } = $props();

  const isRemote = $derived(remoteControl.isComputer);
  const manualTracks = $derived(isRemote ? remoteControl.manualTracks : queue.view.manual);
  const upcomingTracks = $derived(isRemote ? remoteControl.upcomingTracks : queue.view.upcoming);
  const clearable = $derived(!isRemote && (manualTracks.length > 0 || upcomingTracks.length > 0));

  /** The whole queue, not only the displayed tracks (gitea#327). */
  async function saveAsPlaylist() {
    try {
      const trackIds = await commands.queueTrackIds();
      if (trackIds.length === 0) return;
      openPlaylistPicker({
        trackIds,
        label: `${t.player.queue} · ${t.common.tracks(trackIds.length)}`,
      });
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  /** Undoes the last clear or removal (gitea#349), if the queue has not changed since. */
  async function undo() {
    try {
      if (!(await commands.restoreQueue()))
        pushToast({ level: "info", message: t.player.undoGone });
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  async function clear() {
    // The button goes away with the tracks.
    focusList(() => !clearable);
    try {
      await commands.clearQueue();
      pushUndoToast(t.player.queueCleared, undo);
    } catch (e) {
      pendingFocus = null;
      pushToast({ level: "error", message: String(e) });
    }
  }

  async function remove(index: number) {
    const left = manualTracks.length - 1;
    keepFocus(index, Math.min(index, left - 1), () => manualTracks.length <= left);
    if (isRemote) {
      const track = manualTracks[index];
      const sent = !!track && (await sendRemote({ kind: "remove", trackId: track.id }));
      if (!sent) pendingFocus = null;
      return;
    }
    try {
      await commands.removeFromQueue(index);
      pushUndoToast(t.player.removedFromQueue, undo);
    } catch (e) {
      pendingFocus = null;
      pushToast({ level: "error", message: String(e) });
    }
  }

  /** Suggestion mixed into the list (#379): undone like any other removal. */
  async function removeSuggestion(track: Track) {
    // The track that takes its place has no such button.
    focusList(() => !queue.view.suggestedNext);
    try {
      await commands.removeSuggestion(track.id);
      pushUndoToast(t.player.removedFromQueue, undo);
    } catch (e) {
      pendingFocus = null;
      pushToast({ level: "error", message: String(e) });
    }
  }

  const currentTrack = $derived(isRemote ? remoteControl.currentTrack : player.currentTrack);

  /** Plays a track of the queue (gitea#167): those before it are skipped. */
  async function play(part: QueuePart, index: number, track: Track) {
    if (isRemote) {
      await sendRemote({ kind: "jump", part, index, trackId: track.id });
      return;
    }
    try {
      await commands.playFromQueue(part, index, track.id);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  // Reordering the manual queue (gitea#80): drag and drop, Alt+↑ / Alt+↓, menu.
  // Android (gitea#450): HTML5 dragging does not work with a finger and a long press opens the menu
  // of the track; a handle on the right of the row grabs it right away (`touchReorder`).
  // No optimistic display: the list changes on the backend's `queue-state`.
  let manualList = $state<HTMLElement>();
  const reorder = new Reorder((from, to) => move(from, to));
  const manualItems = () =>
    Array.from(manualList?.querySelectorAll<HTMLElement>(".queue-item") ?? []);
  let root = $state<HTMLElement>();
  /** Focus to put back once the queue is received (`ready`): the row that held it is drawn again,
   *  elsewhere or not at all. Without a `target`, the list itself has it, so that Tab goes on from
   *  there (#413). */
  let pendingFocus: { ready: () => boolean; target: () => HTMLElement | undefined } | null = null;

  function buttonsOf(row: Element | undefined): RowButtons<HTMLElement> {
    const all = (part: string) =>
      Array.from(row?.querySelectorAll<HTMLElement>(`${part} button`) ?? []);
    return { play: all(".cover")[0], artists: all(".sub"), actions: all(".actions") };
  }

  /** The button focused in the row `from` of the manual queue will be the same one of the row
   *  `to`. */
  function keepFocus(from: number, to: number, ready = () => true) {
    const row = manualList?.children[from];
    const focused = document.activeElement;
    if (!(focused instanceof HTMLButtonElement) || !row?.contains(focused)) return;
    const buttons = buttonsOf(row);
    const target = () => sameButton(focused, buttons, buttonsOf(manualList?.children[to]));
    pendingFocus = { ready, target };
  }

  /** The focused button of the list goes away, with nothing in its place. */
  function focusList(ready: () => boolean) {
    if (root?.contains(document.activeElement)) pendingFocus = { ready, target: () => undefined };
  }

  async function move(from: number, to: number) {
    // Another change of the queue may come first: the focus waits for the row to be in its place.
    const id = manualTracks[from]?.id;
    keepFocus(from, to, () => manualTracks[to]?.id === id);
    try {
      await commands.moveInQueue(from, to);
    } catch (e) {
      pendingFocus = null;
      pushToast({ level: "error", message: String(e) });
    }
  }

  $effect(() => {
    void manualTracks;
    void upcomingTracks;
    if (!pendingFocus?.ready()) return;
    const target = pendingFocus.target();
    pendingFocus = null;
    // The user went elsewhere in the meantime.
    const focused = document.activeElement;
    if (focused && focused !== document.body && !root?.contains(focused)) return;
    if (target) target.focus();
    else root?.focus({ preventScroll: true });
  });

  function onKeydown(e: KeyboardEvent, i: number) {
    if (isRemote) return;
    const to = keyboardMove(e, i, manualTracks.length);
    if (to !== null) move(i, to);
  }

  const empty = $derived(
    manualTracks.length === 0 && upcomingTracks.length === 0 && (!current || !currentTrack),
  );
</script>

<div class="queue-list" role="group" aria-label={t.player.queue} tabindex="-1" bind:this={root}>
  {#if clearable}
    <div class="queue-actions">
      <button
        class="queue-clear queue-save"
        onclick={saveAsPlaylist}
        title={t.player.saveQueueHint}
      >
        {t.player.saveQueue}
      </button>
      <button class="queue-clear" onclick={clear} title={t.player.clearQueueHint}>
        {t.player.clearQueue}
      </button>
    </div>
  {/if}

  {#if current && currentTrack}
    <h3>{t.player.nowPlaying}</h3>
    <div role="list">
      <TrackRow
        track={currentTrack}
        active
        compact
        actions={false}
        note={suggestionPlaying() ? t.player.suggestion : undefined}
        noteIcon="sparkle"
      />
    </div>
  {/if}

  {#if manualTracks.length > 0}
    <h3 title={isRemote ? undefined : t.player.reorderHint}>{t.player.nextInQueue}</h3>
    <div
      role="list"
      class="queue-manual"
      bind:this={manualList}
      ondragleave={(e) => !isRemote && reorder.dragleave(e, manualList)}
    >
      {#each manualTracks as track, i (`${i}-${track.id}`)}
        {@const last = manualTracks.length - 1}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="queue-item"
          class:touch={platform.mobile && !isRemote}
          class:dragging={!isRemote && reorder.from === i}
          class:drop-before={!isRemote && reorder.marker(i)}
          class:drop-after={!isRemote && i === last && reorder.marker(i + 1)}
          draggable={!isRemote && !platform.mobile ? "true" : undefined}
          ondragstart={(e) => !isRemote && reorder.dragstart(e, i)}
          ondragover={(e) => !isRemote && reorder.dragover(e, i)}
          ondrop={(e) => !isRemote && reorder.drop(e)}
          ondragend={() => !isRemote && reorder.end()}
          onkeydown={(e) => onKeydown(e, i)}
          use:touchReorder={{
            enabled: platform.mobile && !isRemote,
            index: i,
            reorder,
            items: manualItems,
            handle: ".queue-handle",
          }}
        >
          <TrackRow
            {track}
            compact
            onPlay={() => play("manual", i, track)}
            onRemove={() => remove(i)}
            onMoveUp={!isRemote && i > 0 ? () => move(i, i - 1) : undefined}
            onMoveDown={!isRemote && i < last ? () => move(i, i + 1) : undefined}
            addedBy={isRemote ? undefined : guestOf(track.id)}
          />
          {#if platform.mobile && !isRemote}
            <!-- For keyboard and screen readers: Alt+↑ / Alt+↓ and the menu's Move up / Down. -->
            <span class="queue-handle" aria-hidden="true"><Icon name="grip" size={18} /></span>
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if upcomingTracks.length > 0}
    {#if !isRemote && queue.view.radio}
      <!-- The rest is a radio that extends the exhausted queue (gitea#78). -->
      <h3 class="queue-radio">
        <Icon name="radio" size={14} />
        <span>{t.player.radioFrom(fullTitle(queue.view.radio))}</span>
      </h3>
    {:else}
      <h3>{t.player.upNext}</h3>
    {/if}
    <div role="list">
      {#each upcomingTracks as track, i (`${i}-${track.id}`)}
        {@const suggested = !isRemote && i === 0 && queue.view.suggestedNext}
        <TrackRow
          {track}
          compact
          actions={suggested}
          note={suggested ? t.player.suggestion : undefined}
          noteIcon="sparkle"
          onPlay={() => play("upcoming", i, track)}
          onRemove={suggested ? () => removeSuggestion(track) : undefined}
        />
      {/each}
      <!-- gitea#399: on February 29th, a fake "hidden track" closes the queue, like on a disc.
           Neither clickable, nor read by screen readers. -->
      {#if !isRemote && eggs.date === "leapDay"}
        <div class="hidden-track" aria-hidden="true">
          <span class="hidden-title">{t.eggs.hiddenTrack}</span>
          <span class="hidden-time mono">–:––</span>
        </div>
      {/if}
    </div>
  {/if}

  {#if empty}
    <p class="muted">{t.player.queueEmpty}</p>
  {/if}
</div>

<style>
  /* Only from the script, once nothing is left where the focus was. */
  .queue-list:focus {
    outline: none;
  }

  .queue-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin: 0 6px;
  }

  .queue-clear {
    padding: 4px 10px;
    border: 1px solid var(--border) !important;
    border-radius: 999px;
    font-size: 12px;
    color: var(--text-muted);
    background: var(--control-bg, none);
  }

  .queue-clear:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  :global([data-theme="studio"]) .queue-clear {
    border-radius: 0;
  }

  .queue-item {
    position: relative;
    cursor: grab;
  }

  .queue-item :global(img) {
    -webkit-user-drag: none;
  }

  .queue-item.dragging:not(:global(.touch-dragging)) {
    opacity: 0.4;
  }

  /* Android (gitea#450): the row and its handle side by side. */
  .queue-item.touch {
    display: flex;
    align-items: center;
    cursor: default;
  }

  .queue-item.touch > :global(.row) {
    flex: 1;
    min-width: 0;
  }

  .queue-handle {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    align-self: stretch;
    width: 36px;
    color: var(--text-muted);
    /* A finger placed here moves the row, never the page. */
    touch-action: none;
  }

  /* Row grabbed by finger: it follows the finger, above the others (like `HomeEditor`). */
  .queue-item:global(.touch-dragging) {
    z-index: 1;
    border-radius: var(--radius);
    transform: translateY(var(--drag-y, 0px)) scale(1.02);
    background: linear-gradient(var(--bg-raised), var(--bg-raised)), var(--bg);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
  }

  .queue-item:global(.touch-dragging) .queue-handle {
    color: var(--accent-text);
  }

  .queue-item.drop-before::before,
  .queue-item.drop-after::after {
    content: "";
    position: absolute;
    left: 6px;
    right: 6px;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    pointer-events: none;
  }

  .queue-item.drop-before::before {
    top: -1px;
  }

  .queue-item.drop-after::after {
    bottom: -1px;
  }

  h3 {
    margin: 16px 10px 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .queue-radio {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
    color: var(--accent-text);
  }

  .queue-radio span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .queue-radio :global(svg) {
    flex-shrink: 0;
  }

  .hidden-track {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    margin: 2px 6px;
    padding: 8px 10px;
    border: 1px dashed var(--border);
    border-radius: 6px;
    font-size: 13px;
    font-style: italic;
    color: var(--text-muted);
    opacity: 0.7;
    cursor: default;
    user-select: none;
  }

  .muted {
    margin: 0 10px;
    color: var(--text-muted);
  }
</style>
