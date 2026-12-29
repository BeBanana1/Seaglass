<script lang="ts">
  // Android (gitea#173): lyrics or queue fullscreen sheet in "Now playing", with playback controls.
  import type { Track } from "../../lib/ipc";
  import { coverSmall, fullTitle } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import Lyrics from "../../components/Lyrics.svelte";
  import Progress from "../../components/Progress.svelte";
  import QueueList from "../../components/QueueList.svelte";
  import SuggestionMark from "../../components/SuggestionMark.svelte";
  import Transport from "../../components/Transport.svelte";

  let { current, lyricsOpen }: { current: Track | null; lyricsOpen: boolean } = $props();
</script>

<div class="np-sheet">
  <div class="np-sheet-head">
    {#if current}
      {#if current.album.coverUrl}<img src={coverSmall(current.album)} alt="" />{/if}
      <div class="np-sheet-meta">
        <span class="np-sheet-title">{fullTitle(current)}</span>
        <span class="np-sheet-artist">
          <SuggestionMark />{current.artists.map((a) => a.name).join(", ")}
        </span>
      </div>
    {/if}
  </div>
  {#if lyricsOpen}
    <section class="panel np-panel np-lyrics np-sheet-body" aria-label={t.views.nowPlaying.lyrics}>
      <Lyrics />
    </section>
  {:else}
    <section class="panel np-panel np-queue np-sheet-body" aria-label={t.player.queue}>
      <QueueList current={false} />
    </section>
  {/if}
  <div class="controls np-sheet-controls">
    <Progress />
    <Transport />
  </div>
</div>

<style>
  /* Android (gitea#173): lyrics or queue fullscreen. Small header next to the top buttons, panel
     over the whole remaining height, progress and controls at the bottom. */
  .np-sheet {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
    padding: calc(var(--safe-top) + 8px) 12px calc(var(--safe-bottom) + 12px);
  }

  .np-sheet-head {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    /* Room for the three top buttons (Lyrics, Queue, Close). */
    padding-right: 140px;
  }

  .np-sheet-head img {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-cover, 6px);
    object-fit: cover;
  }

  .np-sheet-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .np-sheet-title,
  .np-sheet-artist {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .np-sheet-title {
    font-size: 14px;
    font-weight: 600;
  }

  .np-sheet-artist {
    font-size: 12px;
    color: var(--text-muted);
  }

  :global([data-theme="studio"]) .np-panel,
  :global([data-theme="atelier"]) .np-panel {
    border: 1px solid var(--border);
  }

  /* Android prefix: without it, Android's `.np-panel` rule (more specific) wins on the width
     and the bottom margin, and the tile is shifted to the left (gitea#242). */
  :global(:root[data-platform="android"]) .np-sheet .np-sheet-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    width: auto;
    height: auto;
    min-height: 0;
    margin: 0;
    padding: 12px 8px;
    overflow: hidden;
  }

  /* Same prefix as the rule above, otherwise its `overflow: hidden` wins and the queue no
     longer scrolls (gitea#342). */
  :global(:root[data-platform="android"]) .np-sheet .np-queue {
    overflow: auto;
  }

  .np-sheet-controls {
    display: flex;
    flex-direction: column;
    align-items: center;
    flex: none;
    gap: 10px;
    margin: 0;
  }
</style>
