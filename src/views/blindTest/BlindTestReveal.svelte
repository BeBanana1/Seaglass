<script lang="ts">
  // Revealed round of a blind test (gitea#434): cover, verdict, track metadata, and Jam scoreboard.
  import { commands, type BlindRoundResult, type BlindTestView } from "../../lib/ipc";
  import { artistNames, coverLarge, fullTitle } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import Icon from "../../components/Icon.svelte";
  import LikeButton from "../../components/LikeButton.svelte";
  import BlindScoreboard from "../../components/BlindScoreboard.svelte";
  import { roundVerdict } from "./verdict";

  let {
    view,
    result,
    busy,
    onrun,
  }: {
    view: BlindTestView;
    result: BlindRoundResult;
    busy: boolean;
    onrun: (action: () => Promise<unknown>) => void;
  } = $props();

  const lastRound = $derived(view.round >= view.rounds);
  const multi = $derived(view.party.jam);
  const hostPlaying = $derived(view.party.hostPlays);
</script>

<div class="round revealed">
  <div class="cover">
    {#if coverLarge(result.track.album)}<img src={coverLarge(result.track.album)} alt="" />{/if}
  </div>
  {#if hostPlaying}
    <p class="verdict" class:good={result.points > 0}>
      {roundVerdict(result)} <span class="points">{t.blindTest.points(result.points)}</span>
    </p>
  {/if}
  <div class="answer-track">
    <span class="track-title" class:found={result.title}>{fullTitle(result.track)}</span>
    <span class="track-artist" class:found={result.artist}>{artistNames(result.track)}</span>
    <LikeButton track={result.track} />
  </div>
  {#if result.answer}<p class="hint small">{t.blindTest.yourAnswer(result.answer)}</p>{/if}
  {#if result.correct !== null && result.chosen !== null && result.chosen !== result.correct}
    <p class="hint small">
      {t.blindTest.yourAnswer(`${view.choices[result.chosen]?.title ?? ""}`)}
    </p>
  {/if}
  <button class="primary" disabled={busy} onclick={() => onrun(() => commands.blindTestNext())}>
    {lastRound ? t.blindTest.seeScore : t.blindTest.next}
    <Icon name="next" size={16} />
  </button>
  {#if multi}<BlindScoreboard players={view.players} round={result.players} />{/if}
</div>

<style>
  .hint {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .hint.small {
    font-size: 13px;
  }

  .primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 18px;
    border-radius: var(--radius-pill);
    font-weight: 600;
    clip-path: var(--control-clip);
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .primary:hover:not(:disabled) {
    background: var(--accent-strong);
  }

  .primary:disabled {
    opacity: 0.5;
  }

  .round :global(.blind-scoreboard) {
    max-width: 480px;
    margin-top: 12px;
    text-align: left;
  }

  .round {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    text-align: center;
  }

  .cover {
    width: 168px;
    height: 168px;
    border-radius: var(--radius-cover, 8px);
    overflow: hidden;
    background: var(--bg-raised);
    box-shadow: var(--shadow-cover, 0 8px 24px rgb(0 0 0 / 0.4));
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .verdict {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
    color: var(--text-muted);
  }

  .verdict.good {
    color: var(--accent-text);
  }

  .points {
    font-size: 14px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .answer-track {
    display: grid;
    grid-template-columns: auto auto;
    align-items: center;
    column-gap: 10px;
  }

  .track-title {
    font-weight: 600;
  }

  .track-artist {
    font-size: 13px;
    color: var(--text-muted);
  }

  .answer-track .track-title {
    font-size: 18px;
  }

  .answer-track .track-artist {
    grid-row: 2;
  }

  .answer-track :global(.like-button) {
    grid-row: 1 / 3;
    grid-column: 2;
  }

  .track-title.found,
  .track-artist.found {
    color: var(--accent-text);
  }

  :global(:root[data-platform="android"]) .cover {
    width: 128px;
    height: 128px;
  }
</style>
