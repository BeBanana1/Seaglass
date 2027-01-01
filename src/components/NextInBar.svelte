<script lang="ts">
  // Next track in the player bar (#444): one line under the artists, or a block with its cover next
  // to the current track where the column has room. The bar holds both, the width of its left column
  // (the `now` container of `PlayerBar`) shows one.
  import { artistNames, coverSmall, fullTitle } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import type { NextInBar } from "../lib/nextInBar";
  import Icon from "./Icon.svelte";

  let {
    next,
    block = false,
    onOpen,
  }: {
    next: NextInBar;
    /** With the cover, for a wide window. */
    block?: boolean;
    /** Opens the queue rather than playing the track: a click here is often a slip. */
    onOpen: () => void;
  } = $props();

  const title = $derived(fullTitle(next.track));
  const artists = $derived(artistNames(next.track));
  const name = $derived(artists ? `${title} – ${artists}` : title);
  /** Whole text, for the tooltip and screen readers: the icon says "next" to the eye only. */
  const text = $derived(next.suggested ? t.player.suggestedInBar(name) : t.player.nextInBar(name));
</script>

{#if block}
  <button class="next-block" onclick={onOpen} title={text} aria-label={text}>
    <!-- Lazy: not loaded while the line is shown instead. -->
    {#if next.track.album.coverUrl}
      <img class="next-cover" src={coverSmall(next.track.album)} alt="" loading="lazy" />
    {/if}
    <span class="next-text">
      <span class="next-label">{next.suggested ? t.player.suggestion : t.player.upNext}</span>
      <span class="next-title">{title}</span>
      {#if artists}<span class="next-artists">{artists}</span>{/if}
    </span>
  </button>
{:else}
  <button class="next-track" onclick={onOpen} title={text} aria-label={text}>
    <Icon name={next.suggested ? "sparkle" : "next"} size={12} filled />
    <span class="next-line">
      <span class="next-title">{title}</span>{artists ? ` – ${artists}` : ""}
    </span>
  </button>
{/if}

<style>
  .next-track,
  .next-block {
    min-width: 0;
    font-size: 12px;
    color: var(--text-muted);
    text-align: left;
  }

  /* As wide as its text: the rest of the line does nothing. */
  .next-track {
    display: flex;
    align-items: center;
    align-self: flex-start;
    gap: 5px;
    max-width: 100%;
    padding: 0;
  }

  /* Never shrinks: next to a long current title it lost as much of its width as the title did, but
     its cover cannot give any, so its text vanished. The cap leaves the title the larger share. */
  .next-block {
    display: none;
    flex-shrink: 0;
    align-items: center;
    gap: 10px;
    max-width: 42%;
    margin-left: 4px;
    padding: 0 0 0 16px;
    border-left: 1px solid var(--border);
  }

  .next-cover {
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    border-radius: 4px;
    object-fit: cover;
  }

  .next-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .next-line,
  .next-text > * {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .next-title {
    font-weight: 500;
    color: var(--text);
  }

  .next-block .next-title {
    font-size: 13px;
  }

  .next-label {
    font-size: 11px;
  }

  .next-track:hover .next-line,
  .next-block:hover .next-title {
    text-decoration: underline;
  }

  /* About ten letters would be left of the line (with the mini player button, `PlayerBar`). */
  @media (max-width: 900px) {
    .next-track {
      display: none;
    }
  }

  /* From a window of about 1,800 px, less the room Studio's audio chain takes. Narrower, the block
     would cut both titles more than the line does. */
  @container now (min-width: 465px) {
    .next-track {
      display: none;
    }

    .next-block {
      display: flex;
    }
  }

  :global(:is([data-theme="studio"], [data-theme="atelier"])) .next-cover {
    border-radius: 0;
  }
</style>
