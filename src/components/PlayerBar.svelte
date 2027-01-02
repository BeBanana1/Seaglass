<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import { player } from "../lib/stores/player.svelte";
  import { queue } from "../lib/stores/queue.svelte";
  import { barButtonShown, themeOptions, ui } from "../lib/stores/ui.svelte";
  import { coverSmall, fullTitle } from "../lib/format";
  import { go } from "../lib/stores/nav.svelte";
  import { open, runAction } from "../lib/actions";
  import { t } from "../lib/i18n.svelte";
  import { nextInBar } from "../lib/nextInBar";
  import { detailedRoom } from "../lib/barSignalPath";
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
    coverElsewhere,
    queueOpen,
    onToggleQueue,
    onOpenNowPlaying,
  }: {
    /** Signed out, playback can still be stopped; what opens a page of the account is off. */
    signedIn: boolean;
    /** The sidebar shows the cover (#470): the title and the artists take its place. */
    coverElsewhere: boolean;
    queueOpen: boolean;
    onToggleQueue: () => void;
    onOpenNowPlaying: () => void;
  } = $props();

  const track = $derived(player.currentTrack);

  // On their own: `player.state` changes 4 times per second, these two almost never.
  const repeat = $derived(player.state.repeat);
  const blindTest = $derived(player.state.blindTest);
  /** A running timer shows even without its button (#529): it is about to stop the music. */
  const sleepShown = $derived(barButtonShown("sleepTimer") || !!player.state.sleep);
  /** Choices of the theme in use (#513). */
  const options = $derived(themeOptions());
  /** Next track (#444), if the setting shows it. A click on it opens the queue. */
  const next = $derived(
    signedIn && options.showNextTrack ? nextInBar(queue.view, repeat, blindTest) : null,
  );

  // The window is only followed when the full signal path can show (#512): by default, in Studio.
  const roomFor = $derived(detailedRoom(options.barSignalPath, ui.settings.theme));
  const room = $derived(roomFor ? new MediaQuery(roomFor) : null);
  /** The full signal path rather than its chip. */
  const detailed = $derived(room?.current ?? false);
</script>

<!-- The banners are beside the bar, not in it: some themes cut the corners of a `.panel`
     (`clip-path`), with everything that goes past its edges (#460). -->
<div class="player-bar">
  <HiresOffer />
  <MpvIssue />
  <footer class="panel" class:detailed>
    <div class="now">
      {#if track}
        {#if !coverElsewhere}
          <button
            class="cover"
            onclick={onOpenNowPlaying}
            disabled={!signedIn}
            title={t.player.openNowPlaying}
          >
            {#if track.album.coverUrl}<img src={coverSmall(track.album)} alt="" />{/if}
            <span class="expand"><Icon name="add" size={14} /></span>
          </button>
        {/if}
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
            <!-- Artists without a page have no id (0), sometimes several on one track (#348). -->
            <SuggestionMark />{#each track.artists as artist, i (`${i}-${artist.id}`)}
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
      {#if detailed}
        <div class="signal-full"><SignalPath dense /></div>
      {:else}
        <button
          class="signal-chip"
          onclick={onOpenNowPlaying}
          disabled={!signedIn}
          title={t.player.signalPath}
        >
          <SignalPath compact />
        </button>
      {/if}
      <div class="controls">
        {#if barButtonShown("suggestions")}<SuggestionsButton />{/if}
        {#if sleepShown}<SleepTimer />{/if}
        <Volume />
        {#if barButtonShown("miniPlayer")}
          <button
            class="toggle mini"
            onclick={() => runAction("window.mini")}
            disabled={!signedIn}
            title={t.player.miniPlayer}
          >
            <Icon name="miniPlayer" />
          </button>
        {/if}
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
    /* The right column holds a fixed set of controls: at least their width, or they spill over the
       progress bar (#471). The title and the center give way. */
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr) minmax(min-content, 1fr);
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
    color: var(--accent-text);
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

  /* Two rows like the center, the wide one at the bottom: the chip over the controls. Beside them,
     it pushed the transport to the left up to ~1,730 px (#471). */
  .right {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    min-width: 0;
  }

  .controls {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
  }

  /* The full audio chain in place of the chip (#512), beside the controls: on two rows, it would not
     fit the height of the bar. The right column also holds the volume: it takes a bit from the
     center, and as much as its texts need in a narrower window (#443: they ran over each other
     below ~1,450 px). */
  footer.detailed {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) minmax(min-content, 1.5fr);
  }

  .detailed .right {
    flex-direction: row;
    justify-content: flex-end;
    align-items: center;
    gap: 12px;
  }

  .detailed .controls :global(.volume .track) {
    width: 72px;
  }

  .signal-full {
    min-width: 0;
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
    color: var(--accent-text);
  }

  /* Narrow window (#113: 200 % scaling on a 1080p screen leaves about 960 px). The right column
     never goes under its controls, so it takes from the title and the progress bar, and moves the
     transport to the left. Steps that give some room back, measured in every theme: the mini
     player button goes first (Ctrl+M and the palette keep it), with the line of the next track
     (`NextInBar`), then the volume slider and the gaps get shorter. */
  @media (max-width: 900px) {
    .toggle.mini {
      display: none;
    }
  }

  @media (max-width: 780px) {
    footer {
      gap: 12px;
    }

    .controls {
      gap: 8px;
    }

    .controls :global(.volume .track) {
      width: 56px;
    }
  }

  :global([data-theme="studio"]) footer {
    border-top: 1px solid var(--border);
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
