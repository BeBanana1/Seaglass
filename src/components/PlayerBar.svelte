<script lang="ts">
  import { player } from "../lib/stores/player.svelte";
  import { queue } from "../lib/stores/queue.svelte";
  import { ui } from "../lib/stores/ui.svelte";
  import { coverSmall, fullTitle } from "../lib/format";
  import { go } from "../lib/stores/nav.svelte";
  import { open, runAction } from "../lib/actions";
  import { t } from "../lib/i18n.svelte";
  import { nextInBar } from "../lib/nextInBar";
  import HiresOffer from "./HiresOffer.svelte";
  import MpvIssue from "./MpvIssue.svelte";
  import NextInBar from "./NextInBar.svelte";
  import Icon from "./Icon.svelte";
  import LikeButton from "./LikeButton.svelte";
  import Progress from "./Progress.svelte";
  import SignalPath from "./SignalPath.svelte";
  import SleepTimer from "./SleepTimer.svelte";
  import SuggestionMark from "./SuggestionMark.svelte";
  import SuggestionsButton from "./SuggestionsButton.svelte";
  import Transport from "./Transport.svelte";
  import Volume from "./Volume.svelte";

  let {
    signedIn,
    queueOpen,
    onToggleQueue,
    onOpenNowPlaying,
  }: {
    /** Signed out, playback can still be stopped; what opens a page of the account is off. */
    signedIn: boolean;
    queueOpen: boolean;
    onToggleQueue: () => void;
    onOpenNowPlaying: () => void;
  } = $props();

  const track = $derived(player.currentTrack);

  // On their own: `player.state` changes 4 times per second, these two almost never.
  const repeat = $derived(player.state.repeat);
  const blindTest = $derived(player.state.blindTest);
  /** Next track (#444), if the setting shows it. A click on it opens the queue. */
  const next = $derived(
    signedIn && ui.settings.showNextTrack ? nextInBar(queue.view, repeat, blindTest) : null,
  );
</script>

<!-- The banners are beside the bar, not in it: some themes cut the corners of a `.panel`
     (`clip-path`), with everything that goes past its edges (#460). -->
<div class="player-bar">
  <HiresOffer />
  <MpvIssue />
  <footer class="panel">
    <div class="now">
      {#if track}
        <button
          class="cover"
          onclick={onOpenNowPlaying}
          disabled={!signedIn}
          title={t.player.openNowPlaying}
        >
          {#if track.album.coverUrl}<img src={coverSmall(track.album)} alt="" />{/if}
          <span class="expand"><Icon name="add" size={14} /></span>
        </button>
        <div class="meta">
          {#if signedIn && track.album.id > 0}
            <button
              class="title link"
              onclick={() => go({ name: "album", id: track.album.id })}
              title={track.album.title}
            >
              {fullTitle(track)}
            </button>
          {:else}
            <span class="title">{fullTitle(track)}</span>
          {/if}
          <span class="sub">
            <SuggestionMark />
            <!-- Artists without a page have no id (0), sometimes several on one track (#348). -->
            {#each track.artists as artist, i (`${i}-${artist.id}`)}
              {#if i > 0},&nbsp;{/if}{#if signedIn && artist.id > 0}<button
                  class="link"
                  onclick={() => go({ name: "artist", id: artist.id })}
                >
                  {artist.name}
                </button>{:else}<span>{artist.name}</span>{/if}
            {/each}
          </span>
          {#if next}<NextInBar {next} onOpen={onToggleQueue} />{/if}
        </div>
        <LikeButton {track} />
        {#if next}<NextInBar {next} block onOpen={onToggleQueue} />{/if}
      {:else if player.state.blindTest}
        <button
          class="cover blind"
          onclick={() => open({ name: "blindTest" })}
          title={t.blindTest.inProgress}
        >
          <Icon name="game" size={22} />
        </button>
        <div class="meta">
          <button class="title link" onclick={() => open({ name: "blindTest" })}>
            {t.blindTest.inProgress}
          </button>
        </div>
      {:else}
        <span class="sub">{t.player.nothingPlaying}</span>
      {/if}
    </div>

    <div class="center">
      <Transport />
      <Progress />
    </div>

    <div class="right">
      {#if ui.settings.theme === "studio"}
        <div class="signal-full"><SignalPath dense /></div>
      {/if}
      <button
        class="signal-chip"
        onclick={onOpenNowPlaying}
        disabled={!signedIn}
        title={t.player.signalPath}
      >
        <SignalPath compact />
      </button>
      <SuggestionsButton />
      <SleepTimer />
      <Volume />
      <button
        class="toggle mini"
        onclick={() => runAction("window.mini")}
        disabled={!signedIn}
        title={t.player.miniPlayer}
      >
        <Icon name="miniPlayer" />
      </button>
      <button
        class="toggle"
        class:on={queueOpen}
        onclick={onToggleQueue}
        disabled={!signedIn}
        aria-pressed={queueOpen}
        title={t.player.queue}
      >
        <Icon name="queue" />
      </button>
    </div>
  </footer>
</div>

<style>
  .player-bar {
    position: relative;
    height: 100%;
  }

  footer {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr) minmax(0, 1fr);
    align-items: center;
    gap: 20px;
    height: 100%;
    padding: 0 18px;
  }

  .now {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    /* Its width decides how the next track shows (`NextInBar`). */
    container: now / inline-size;
  }

  .cover {
    position: relative;
    flex-shrink: 0;
    width: 56px;
    height: 56px;
    padding: 0;
    border-radius: 6px;
    overflow: hidden;
    background: var(--bg-raised);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.3);
  }

  .cover.blind {
    display: grid;
    place-items: center;
    color: var(--accent);
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.3s;
  }

  .cover:hover:not(:disabled) img {
    transform: scale(1.06);
  }

  .expand {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: var(--text);
    background: rgb(0 0 0 / 0.55);
    opacity: 0;
    transition: opacity var(--motion-fast);
  }

  .cover:hover:not(:disabled) .expand {
    opacity: 1;
  }

  .meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .sub {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: 600;
  }

  .sub {
    font-size: 12px;
    color: var(--text-muted);
  }

  .link:hover {
    color: var(--text);
    text-decoration: underline;
  }

  /* As wide as its text: the rest of the line does nothing. */
  .title.link {
    align-self: flex-start;
    max-width: 100%;
    text-align: left;
  }

  .center {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    min-width: 0;
  }

  .signal-full {
    display: none;
  }

  .toggle {
    padding: 6px;
    color: var(--text-muted);
  }

  .toggle:hover:not(:disabled) {
    color: var(--text);
  }

  .toggle:disabled {
    opacity: 0.4;
  }

  .toggle.on {
    color: var(--accent);
  }

  /* Narrow window (#113: 200 % scaling on a 1080p screen leaves about 960 px). The right column
     is a fixed set of controls wider than its `1fr`: it spilled over the center, the signal chip
     under Repeat, then under Previous / Pause / Next. Steps, measured in every theme: the chip
     goes first (the signal path stays in "Now playing", a click on the cover), then the mini
     player button (Ctrl+M and the palette keep it), then the volume slider gets shorter. */
  @media (max-width: 1180px) {
    .signal-chip {
      display: none;
    }
  }

  /* Cassette's taller tape window reaches the chip's height: it overlapped up to ~1,370 px. */
  @media (max-width: 1380px) {
    :global([data-theme="cassette"]) .signal-chip {
      display: none;
    }
  }

  /* The line of the next track leaves with it (`NextInBar`). */
  @media (max-width: 900px) {
    .toggle.mini {
      display: none;
    }
  }

  @media (max-width: 780px) {
    .right :global(.volume .track) {
      width: 56px;
    }
  }

  /* Studio: the full audio chain replaces the pill, the cover is square.
     The right column also holds the volume: it takes a bit from the center, and as much as its
     texts need in a narrower window (#443: they ran over each other below ~1,450 px). */
  :global([data-theme="studio"]) footer {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) minmax(min-content, 1.5fr);
    border-top: 1px solid var(--border);
  }

  :global([data-theme="studio"]) .signal-full {
    display: block;
    min-width: 0;
  }

  :global([data-theme="studio"]) .signal-chip {
    display: none;
  }

  /* As the pill of the other themes. */
  @media (max-width: 1180px) {
    :global([data-theme="studio"]) .signal-full {
      display: none;
    }
  }

  :global([data-theme="studio"]) .cover {
    border-radius: 0;
    box-shadow: none;
  }

  :global([data-theme="atelier"]) footer {
    border-top: 1px solid var(--text);
  }

  :global([data-theme="atelier"]) .cover {
    border-radius: 0;
    box-shadow: none;
  }

  :global([data-theme="atelier"]) .title {
    font-family: var(--display-family);
    font-size: 15px;
    font-weight: 500;
  }
</style>
