<script lang="ts">
  // Compact "Up next" list shown under the controls when no side panel is open (gitea#167).
  import type { Track } from "../../lib/ipc";
  import { coverSmall, fullTitle } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";

  let {
    tracks,
    suggestedAt,
    onPlay,
  }: {
    tracks: Track[];
    /** Index of the suggestion mixed into the shuffle (#379), -1 without one. */
    suggestedAt: number;
    onPlay: (index: number, track: Track) => void;
  } = $props();

  function subtitle(track: Track, index: number): string {
    const artists = track.artists.map((a) => a.name).join(", ");
    return index === suggestedAt ? `${t.player.suggestion} · ${artists}` : artists;
  }
</script>

<div class="next">
  <span class="label">{t.views.nowPlaying.upNext}</span>
  <ol>
    {#each tracks as next, i (`${i}-${next.id}`)}
      <li>
        <button
          class="next-item"
          onclick={() => onPlay(i, next)}
          title={t.views.row.play(fullTitle(next))}
        >
          {#if next.album.coverUrl}<img
              decoding="async"
              loading="lazy"
              src={coverSmall(next.album)}
              alt=""
            />{/if}
          <span class="t">{fullTitle(next)}</span>
          <span class="a">{subtitle(next, i)}</span>
        </button>
      </li>
    {/each}
  </ol>
</div>

<style>
  .next {
    margin-top: 10px;
  }

  ol {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }

  /* An "Up next" track plays in one click (gitea#167). */
  .next-item {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) minmax(0, 0.8fr);
    align-items: center;
    gap: 10px;
    width: 100%;
    margin: 0 -6px;
    padding: 5px 6px;
    box-sizing: content-box;
    border-radius: 6px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    text-align: left;
    background: none;
  }

  .next-item:hover {
    background: var(--bg-hover);
  }

  li img {
    width: 32px;
    height: 32px;
    border-radius: 3px;
  }

  .t,
  .a {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .a {
    color: var(--text-muted);
  }
</style>
