<script lang="ts">
  // Final summary and track breakdown of a blind test (gitea#434).
  import type { BlindTestView } from "../../lib/ipc";
  import { artistNames, coverSmall, fullTitle } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import BlindScoreboard from "../../components/BlindScoreboard.svelte";
  import { roundVerdict } from "./verdict";

  let {
    view,
    canPlayAgain,
    busy,
    onagain,
    onquit,
  }: {
    view: BlindTestView;
    canPlayAgain: boolean;
    busy: boolean;
    onagain: () => void;
    onquit: () => void;
  } = $props();

  const multi = $derived(view.party.jam);
  const hostPlaying = $derived(view.party.hostPlays);
</script>

<div class="summary">
  <h2>{t.blindTest.finished}</h2>
  {#if hostPlaying}<p class="final">{t.blindTest.score(view.score, view.maxScore)}</p>{/if}
  {#if multi}<BlindScoreboard players={view.players} />{/if}
  {#if hostPlaying && view.bestStreak > 1}<p class="hint">
      {t.blindTest.bestStreak(view.bestStreak)}
    </p>{/if}
  <ol class="results">
    {#each view.results as r, i (i)}
      <li class:good={r.points > 0}>
        {#if coverSmall(r.track.album)}<img src={coverSmall(r.track.album)} alt="" />{:else}<span
            class="thumb"
          ></span>{/if}
        <span class="result-meta">
          <span class="track-title">{fullTitle(r.track)}</span>
          <span class="track-artist">{artistNames(r.track)}</span>
        </span>
        {#if hostPlaying}
          <span class="result-verdict">{roundVerdict(r)}</span>
          <span class="points">{t.blindTest.points(r.points)}</span>
        {/if}
      </li>
    {/each}
  </ol>
  <div class="actions">
    {#if canPlayAgain}<button class="primary" disabled={busy} onclick={onagain}>
        <Icon name="play" size={16} />
        {t.blindTest.again}
      </button>{/if}
    <button class="secondary" disabled={busy} onclick={onquit}>
      {t.blindTest.quit}
    </button>
  </div>
</div>

<style>
  .hint {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .primary,
  .secondary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 18px;
    border-radius: var(--radius-pill);
    font-weight: 600;
    clip-path: var(--control-clip);
  }

  .primary {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .primary:hover:not(:disabled) {
    background: var(--accent-strong);
  }

  .primary:disabled {
    opacity: 0.5;
  }

  .secondary {
    border: 1px solid var(--border);
  }

  .secondary:hover {
    background: var(--bg-hover);
  }

  .summary {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  h2 {
    margin: 0;
  }

  .final {
    margin: 0;
    font-size: 28px;
    font-weight: 700;
    color: var(--accent-text);
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px 0;
    padding: 0;
    list-style: none;
  }

  .results li {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 12px;
    padding: 6px 8px;
    border-radius: var(--radius-card, 8px);
  }

  .results li.good .result-verdict {
    color: var(--accent-text);
  }

  .results img,
  .thumb {
    width: 40px;
    height: 40px;
    border-radius: 4px;
    object-fit: cover;
    background: var(--bg-raised);
  }

  .result-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .result-meta span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .track-title {
    font-weight: 600;
  }

  .track-artist {
    font-size: 13px;
    color: var(--text-muted);
  }

  .result-verdict {
    font-size: 13px;
    color: var(--text-muted);
  }

  .points {
    font-size: 14px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    gap: 10px;
  }

  :global(:root[data-platform="android"]) .results li {
    grid-template-columns: 40px minmax(0, 1fr) auto;
  }

  :global(:root[data-platform="android"]) .result-verdict {
    display: none;
  }
</style>
