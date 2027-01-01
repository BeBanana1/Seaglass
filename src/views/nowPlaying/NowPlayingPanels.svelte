<script lang="ts">
  // Collapsible lyrics and queue side panels of "Now playing" (gitea#20, gitea#5, gitea#119).
  // Wrapperless: both `<aside>`s remain direct grid children of `.scroller`.
  import type { Track } from "../../lib/ipc";
  import { t } from "../../lib/i18n.svelte";
  import { ui } from "../../lib/stores/ui.svelte";
  import { familyOf } from "../../lib/themes";
  import Lyrics from "../../components/Lyrics.svelte";
  import QueueList from "../../components/QueueList.svelte";
  import TrackRow from "../../components/TrackRow.svelte";

  let {
    lyricsOpen,
    queueOpen,
    upNext,
    suggestedAt,
    onPlayUpNext,
    onOpenQueue,
  }: {
    lyricsOpen: boolean;
    queueOpen: boolean;
    upNext: Track[];
    suggestedAt: number;
    onPlayUpNext: (index: number, track: Track) => void;
    onOpenQueue: () => void;
  } = $props();
</script>

{#if lyricsOpen}
  <aside class="panel np-panel np-lyrics" aria-label={t.views.nowPlaying.lyrics}>
    <h2>{t.views.nowPlaying.lyrics}</h2>
    <Lyrics />
    {#if !queueOpen && upNext.length > 0}
      <!-- Without the queue beside them, the next tracks stay visible under the lyrics (gitea#119). -->
      <section class="np-next" aria-label={t.views.nowPlaying.upNext}>
        <div class="np-next-head">
          <h3>{t.views.nowPlaying.upNext}</h3>
          <button class="np-next-all" onclick={onOpenQueue}>
            {t.views.nowPlaying.fullQueue}
          </button>
        </div>
        <div role="list">
          {#each upNext.slice(0, 3) as next, i (`${i}-${next.id}`)}
            <TrackRow
              track={next}
              compact
              actions={false}
              note={i === suggestedAt ? t.player.suggestion : undefined}
              noteIcon="sparkle"
              onPlay={() => onPlayUpNext(i, next)}
            />
          {/each}
        </div>
      </section>
    {/if}
  </aside>
{/if}
{#if queueOpen}
  <aside class="panel np-panel np-queue" aria-label={t.player.queue}>
    <h2>{familyOf(ui.settings.theme) === "hotel" ? t.player.queueHotel : t.player.queue}</h2>
    <QueueList current={false} />
  </aside>
{/if}

<style>
  /* Side panel: under the view by default (narrow window), on the right when there is room. */
  .np-panel {
    position: relative;
    justify-self: center;
    width: min(100% - 48px, 420px);
    margin-bottom: 24px;
    padding: 16px 12px;
  }

  .np-lyrics {
    display: flex;
    flex-direction: column;
    height: min(70vh, 640px);
  }

  h2 {
    margin: 0 8px 4px;
    font-size: 15px;
    font-weight: 600;
  }

  /* "Up next" strip under the lyrics (gitea#119). */
  .np-next {
    flex: none;
    margin-top: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }

  .np-next-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 0 8px 4px;
  }

  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .np-next-all {
    font-size: 12px;
    color: var(--text-muted);
  }

  .np-next-all:hover {
    color: var(--text);
    text-decoration: underline;
  }

  @media (min-width: 901px) {
    :global(.with-panel) .np-panel {
      justify-self: stretch;
      width: auto;
      height: auto;
      margin: 16px 16px 16px 0;
      overflow: auto;
    }

    /* The lyrics scroll in their own area, under the panel's title. */
    :global(.with-panel) .np-lyrics {
      overflow: hidden;
    }
  }

  :global([data-theme="studio"]) .np-panel,
  :global([data-theme="atelier"]) .np-panel {
    border: 1px solid var(--border);
  }

  :global(:root[data-platform="android"]) .np-panel {
    width: calc(100% - 24px);
    margin-bottom: calc(var(--safe-bottom) + 16px);
  }
</style>
