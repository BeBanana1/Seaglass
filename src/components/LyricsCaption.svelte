<!-- Current line of the lyrics above the player bar (#474, desktop), like a subtitle. It never moves:
     the messages shown at the same place stack above it (`--lyrics-room`, `app.css`). -->
<script lang="ts">
  import { untrack } from "svelte";
  import {
    captionRoom,
    followLine,
    followLyrics,
    lyrics,
    syncedLines,
  } from "../lib/stores/lyrics.svelte";
  import { pageShown } from "../lib/stores/player.svelte";
  import { t } from "../lib/i18n.svelte";

  let {
    queueOpen,
    onOpen,
  }: {
    /** The queue takes the right of the window: less width, to stay clear of it. */
    queueOpen: boolean;
    onOpen: () => void;
  } = $props();

  // Nothing is asked for while nobody looks: minimized, or behind the mini player.
  followLyrics(pageShown);
  const lines = $derived(syncedLines());
  let active = $state(-1);
  // `pre`: the line is known before it is drawn, or a new track would first show the one at the
  // place reached in the track before.
  $effect.pre(() => {
    if (!lines) active = -1;
    else if (pageShown()) return followLine(lines, (line) => (active = line));
  });
  /** Empty before the first line and during an instrumental passage. */
  const words = $derived(lines?.[active]?.text ?? "");

  let room = $state(false);
  $effect.pre(() => {
    room = captionRoom(untrack(() => room));
  });
  $effect(() => {
    if (!room) return;
    const root = document.documentElement;
    root.dataset.lyricsRoom = "";
    return () => delete root.dataset.lyricsRoom;
  });
</script>

{#if lines}
  <!-- A fixed name: a screen reader must not read each new line. The panel it opens has the text. -->
  <button
    class="lyrics-caption"
    class:quiet={!words}
    class:beside-queue={queueOpen}
    dir={lyrics.found?.rtl ? "rtl" : undefined}
    onclick={onOpen}
    aria-label={t.player.lyricsCaptionOpen}
    title={t.player.lyricsCaptionOpen}
  >
    {#key active}<span class="words" aria-hidden="true">{words || "♪"}</span>{/key}
  </button>
{/if}

<style>
  /* Centered like the playback buttons, 12 px inside the panel of the page: lower, it would cut its
     border. Under everything else that floats: the selection bar (20), "Now playing" (50), the
     toasts (60). */
  .lyrics-caption {
    /* Left clear on each side: the sidebar, or the queue, wider. */
    --beside: 230px;
    position: fixed;
    bottom: calc(var(--player-height) + 2 * var(--shell-gap) + 12px);
    left: 50%;
    z-index: 10;
    max-width: clamp(280px, 100vw - 2 * var(--beside), 520px);
    padding: 7px 16px;
    border-radius: var(--popover-radius);
    /* Not the font of the titles: some are too heavy or too narrow to be read at a glance. */
    font-family: var(--font-ui);
    font-size: 15px;
    font-weight: 600;
    line-height: 1.35;
    text-align: center;
    color: var(--text);
    /* No frame and no shadow, unlike a toast. */
    background: color-mix(in srgb, var(--dialog-bg) 86%, transparent);
    translate: -50% 0;
  }

  .lyrics-caption.beside-queue {
    --beside: 360px;
  }

  .lyrics-caption:hover {
    background: var(--dialog-bg);
  }

  /* Still there under the keyboard focus, which would go back to the top of the page. */
  .lyrics-caption.quiet:not(:focus-visible) {
    visibility: hidden;
  }

  .words {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    text-wrap: balance;
    animation: caption-in 0.2s ease-out;
  }

  @keyframes caption-in {
    from {
      opacity: 0;
    }
  }
</style>
