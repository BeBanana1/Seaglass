<script lang="ts">
  // Main "Now playing" stage: cover, track info, actions, playback controls, signal path, "Up next".
  import type { Track } from "../../lib/ipc";
  import { coverLarge, formatStream, fullTitle } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { playedFrom } from "../../lib/playSource";
  import { go } from "../../lib/stores/nav.svelte";
  import { player } from "../../lib/stores/player.svelte";
  import { queue } from "../../lib/stores/queue.svelte";
  import Progress from "../../components/Progress.svelte";
  import SignalPath from "../../components/SignalPath.svelte";
  import Transport from "../../components/Transport.svelte";
  import Volume from "../../components/Volume.svelte";
  import NowPlayingActions from "./NowPlayingActions.svelte";
  import UpNextList from "./UpNextList.svelte";

  let {
    track,
    upNext,
    showUpNext,
    onPlayUpNext,
  }: {
    track: Track;
    upNext: Track[];
    showUpNext: boolean;
    onPlayUpNext: (index: number, track: Track) => void;
  } = $props();

  const stream = $derived(player.state.stream);
  /** Other hi-res edition actually played (#111). */
  const edition = $derived(stream?.hiresEdition ?? null);
  const from = $derived(playedFrom(queue.view.source));
</script>

<div class="layout">
  <div class="art">
    {#if track.album.coverUrl}
      <img src={coverLarge(track.album)} alt="" />
    {/if}
  </div>
  <div class="info">
    <span class="label">{t.views.nowPlaying.title}</span>
    <h1 class="display">{fullTitle(track)}</h1>
    <div class="who">
      {#each track.artists as artist, i (artist.id)}
        {#if i > 0},&nbsp;{/if}<button
          class="link"
          onclick={() => go({ name: "artist", id: artist.id })}
        >
          {artist.name}
        </button>
      {/each}
    </div>
    <button class="link album" onclick={() => go({ name: "album", id: track.album.id })}>
      {track.album.title}
    </button>
    {#if edition && stream}
      <!-- Stream taken from another hi-res edition (#18, #111): the track stays the one
           chosen (like, playlists, queue), only the sound's source is shown. -->
      <div class="played-from played-edition" title={t.player.hiresEditionHint}>
        <span class="played-from-label">{t.views.nowPlaying.playedEdition}</span>
        <button class="link played-from-link" onclick={() => go({ name: "album", id: edition.id })}>
          {edition.title}
        </button>
        <span class="played-edition-format">· {formatStream(stream)}</span>
      </div>
    {/if}
    {#if from}
      <div class="played-from">
        <span class="played-from-label">{t.views.nowPlaying.playedFrom}</span>
        <button class="link played-from-link" onclick={() => go(from.route)}>
          {from.label}
        </button>
      </div>
    {/if}
    <NowPlayingActions {track} />

    <div class="controls">
      <Progress large />
      <Transport large />
      <Volume />
    </div>

    <div class="signal"><SignalPath /></div>

    {#if showUpNext && upNext.length > 0}
      <UpNextList tracks={upNext} onPlay={onPlayUpNext} />
    {/if}
  </div>
</div>

<style>
  .layout {
    position: relative;
    display: grid;
    grid-template-columns: minmax(240px, 46vh) minmax(320px, 560px);
    align-items: center;
    gap: clamp(32px, 6vw, 88px);
    margin: auto;
    padding: 48px;
  }

  .art {
    aspect-ratio: 1;
    border-radius: var(--radius-cover, 14px);
    overflow: hidden;
    background: var(--bg-raised);
    box-shadow: var(
      --shadow-cover,
      0 30px 80px rgb(0 0 0 / 0.5),
      0 0 120px color-mix(in oklab, var(--album) 35%, transparent)
    );
  }

  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .info {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  h1 {
    margin: 0;
    font-size: clamp(28px, 4.2vw, 52px);
    line-height: 1.05;
  }

  .who {
    font-size: 16px;
    color: var(--text-muted);
  }

  .link {
    color: var(--text);
  }

  .link.album {
    align-self: flex-start;
    text-align: left;
    color: var(--text-muted);
  }

  .link:hover {
    text-decoration: underline;
  }

  /* "Played from" (#124): discreet label, clickable name. */
  .played-from {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    font-size: 13px;
  }

  .played-from-label {
    flex: none;
    color: var(--text-muted);
  }

  .played-from-link {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .played-edition-format {
    flex: none;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .controls {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 18px;
    margin: 22px 0 8px;
  }

  .signal {
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--bg-raised);
    backdrop-filter: blur(12px);
  }

  @media (max-width: 900px) {
    .layout {
      grid-template-columns: minmax(0, 420px);
      padding: 72px 24px 24px;
    }
  }

  @media (min-width: 901px) {
    :global(.with-panel) .layout {
      grid-template-columns: minmax(200px, min(46vh, 32vw)) minmax(320px, 560px);
      gap: clamp(32px, 4vw, 64px);
    }
  }

  /* In between: queue on the right, cover above the controls. */
  @media (min-width: 901px) and (max-width: 1280px) {
    :global(.with-panel) .layout {
      grid-template-columns: minmax(0, 420px);
      padding: 72px 32px 32px;
    }
  }

  /* Two panels: cover above the controls as long as there is no room beside them. */
  @media (max-width: 1799px) {
    :global(.two-panels) .layout {
      grid-template-columns: minmax(0, 420px);
      padding: 72px 32px 32px;
    }
  }

  /* Seaglass: follow the album cover's hue lightly. */
  :global([data-theme="seaglass"]) .signal {
    border-color: color-mix(in oklab, var(--album) 28%, var(--border));
    background: color-mix(in oklab, var(--album) 14%, rgb(12 24 27 / 0.58));
  }

  /* Studio: no blur, sharp grid, cover without a colored shadow. */
  :global([data-theme="studio"]) .art {
    box-shadow: none;
    outline: 1px solid var(--border);
  }

  :global([data-theme="studio"]) .signal {
    border-radius: 0;
    backdrop-filter: none;
  }

  /* Android (#146): no blur recomputed every frame under the animated signal path. */
  :global(:root[data-platform="android"]) .signal {
    backdrop-filter: none;
  }

  /* Atelier: magazine page, no blurred background. */
  :global([data-theme="atelier"]) .art {
    box-shadow: 18px 18px 0 color-mix(in oklab, var(--album) 35%, var(--bg));
  }

  :global([data-theme="atelier"]) .signal {
    border-radius: 0;
    border-color: var(--text);
    background: transparent;
  }

  :global([data-theme="atelier"]) h1 {
    font-size: clamp(32px, 5vw, 64px);
  }

  :global(:root[data-platform="android"]) .layout {
    gap: 16px;
    padding: calc(var(--safe-top) + 56px) 20px calc(var(--safe-bottom) + 24px);
  }

  /* #195: everything down to play / pause fits above the phone's buttons. No "Now playing"
     label (the whole screen says it), cover height bounded on short screens, album and
     "Played from" on one line, tighter controls. */
  :global(:root[data-platform="android"]) .art {
    width: min(100%, 40dvh);
    justify-self: center;
  }

  :global(:root[data-platform="android"]) .info {
    gap: 8px;
  }

  :global(:root[data-platform="android"]) .info > .label {
    display: none;
  }

  :global(:root[data-platform="android"]) .link.album {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  :global(:root[data-platform="android"]) .controls {
    gap: 12px;
    margin: 12px 0 8px;
  }

  :global(:root[data-platform="android"]) .controls :global(.volume) {
    display: none;
  }
</style>
