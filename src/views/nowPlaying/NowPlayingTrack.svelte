<script lang="ts">
  // Main "Now playing" stage: cover, track info, actions, playback controls, signal path, "Up next".
  import type { Track } from "../../lib/ipc";
  import { coverLarge, formatStream, fullTitle } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { playedFrom } from "../../lib/playSource";
  import { go } from "../../lib/stores/nav.svelte";
  import { suggestionPlaying } from "../../lib/suggestions";
  import { openDeviceMenu } from "../../lib/stores/handoff.svelte";
  import { player } from "../../lib/stores/player.svelte";
  import { platform } from "../../lib/platform.svelte";
  import { queue } from "../../lib/stores/queue.svelte";
  import { remoteControl, skipNext, skipPrevious } from "../../lib/stores/remoteControl.svelte";
  import { themeOptions } from "../../lib/stores/ui.svelte";
  import { swipe } from "../../lib/swipe";
  import CoverButton from "../../components/CoverButton.svelte";
  import Icon from "../../components/Icon.svelte";
  import Progress from "../../components/Progress.svelte";
  import SignalPath from "../../components/SignalPath.svelte";
  import SuggestionMark from "../../components/SuggestionMark.svelte";
  import Transport from "../../components/Transport.svelte";
  import Volume from "../../components/Volume.svelte";
  import NowPlayingActions from "./NowPlayingActions.svelte";
  import UpNextList from "./UpNextList.svelte";

  let {
    track,
    upNext,
    suggestedAt,
    showUpNext,
    onPlayUpNext,
  }: {
    track: Track;
    upNext: Track[];
    suggestedAt: number;
    showUpNext: boolean;
    onPlayUpNext: (index: number, track: Track) => void;
  } = $props();

  const isRemote = $derived(remoteControl.isComputer);
  const cover = $derived(coverLarge(track.album));
  const stream = $derived(isRemote ? null : player.state.stream);
  /** Other hi-res edition actually played (gitea#111). */
  const edition = $derived(stream?.hiresEdition ?? null);
  const from = $derived(isRemote ? null : playedFrom(queue.view.source));
  const suggested = $derived(suggestionPlaying());
  /** List it was suggested in (#476): why this track plays. */
  const suggestedFrom = $derived(suggested ? playedFrom(queue.view.suggestedFrom) : null);
  const hasNext = $derived(isRemote ? !!remoteControl.view?.hasNext : player.state.hasNext);
  const coverShape = $derived(themeOptions().coverShape);
  let deviceBadge = $state<HTMLButtonElement>();
</script>

<div class="layout">
  <!-- Android (#439): the cover swiped to the left or right changes track, like the buttons. -->
  <div
    class="art"
    data-cover-shape={coverShape === "theme" ? undefined : coverShape}
    use:swipe={{
      enabled: platform.mobile,
      left: hasNext ? skipNext : undefined,
      right: skipPrevious,
      after: "through",
      key: track.id,
    }}
  >
    {#if cover && !platform.mobile}
      <!-- Not on Android, where the cover is swiped: it would open by accident (#494). -->
      <CoverButton url={cover} title={track.album.title || fullTitle(track)}>
        <img src={cover} alt="" />
      </CoverButton>
    {:else if cover}
      <img src={cover} alt="" />
    {/if}
  </div>
  <div class="info">
    {#if isRemote}
      <button
        class="remote-device"
        class:err={remoteControl.connection === "error"}
        bind:this={deviceBadge}
        onclick={() => deviceBadge && openDeviceMenu(deviceBadge)}
      >
        <Icon name="devices" size={14} />
        <span>
          {remoteControl.connection === "connecting"
            ? t.handoff.connecting
            : remoteControl.error
              ? remoteControl.error
              : t.handoff.playingOn(remoteControl.host ?? "")}
        </span>
      </button>
    {/if}
    {#if suggested}
      <SuggestionMark badge />
    {:else}
      <span class="label">{t.views.nowPlaying.title}</span>
    {/if}
    <h1 class="display">{fullTitle(track)}</h1>
    <div class="who">
      {#each track.artists as artist, i (`${i}-${artist.id}`)}
        {#if i > 0},&nbsp;{/if}{#if artist.id > 0}<button
            class="link"
            onclick={() => go({ name: "artist", id: artist.id })}
          >
            {artist.name}
          </button>{:else}<span>{artist.name}</span>{/if}
      {/each}
    </div>
    {#if track.album.id > 0}
      <button class="link album" onclick={() => go({ name: "album", id: track.album.id })}>
        {track.album.title}
      </button>
    {:else if track.album.title}
      <span class="album muted-album">{track.album.title}</span>
    {/if}
    {#if edition && stream}
      <!-- Stream taken from another hi-res edition (gitea#18, gitea#111): the track stays the one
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
    {:else if suggestedFrom}
      <div class="played-from">
        <span class="played-from-label">{t.views.nowPlaying.suggestedFrom}</span>
        <button class="link played-from-link" onclick={() => go(suggestedFrom.route)}>
          {suggestedFrom.label}
        </button>
      </div>
    {:else if suggested}
      <!-- In a queue without a page, or recalled from an earlier list. -->
      <div class="played-from">
        <span class="played-from-label">{t.views.nowPlaying.suggested}</span>
      </div>
    {/if}
    <NowPlayingActions {track} />

    <div class="controls" class:remote-controls={isRemote}>
      <Progress large />
      <Transport large />
      <!-- The phone's own volume is its buttons': mounted only to drive a computer (#277). -->
      {#if !platform.mobile || isRemote}<Volume />{/if}
    </div>

    {#if !isRemote}
      <div class="signal"><SignalPath /></div>
    {/if}

    {#if showUpNext && upNext.length > 0}
      <UpNextList tracks={upNext} {suggestedAt} onPlay={onPlayUpNext} />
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

  /* `block`: inline, it left 4 px under it where a theme does not cut the frame (Art deco). */
  .art img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* Cover shapes chosen in Settings › Themes › Customize (#571). */
  .art[data-cover-shape="square"] {
    border-radius: 0;
    box-shadow: none;
    outline: none;
  }

  .art[data-cover-shape="round"] {
    border-radius: 50%;
    overflow: hidden;
    box-shadow:
      0 20px 56px rgb(0 0 0 / 0.35),
      0 0 0 1px color-mix(in oklab, var(--text) 14%, transparent);
  }

  .art[data-cover-shape="vinyl"] {
    position: relative;
    display: grid;
    place-items: center;
    border-radius: 50%;
    overflow: hidden;
    background:
      conic-gradient(
        from -35deg,
        rgb(255 255 255 / 0.14) 0deg,
        rgb(255 255 255 / 0.02) 32deg,
        transparent 70deg,
        rgb(255 255 255 / 0.09) 145deg,
        rgb(255 255 255 / 0.16) 175deg,
        rgb(255 255 255 / 0.02) 212deg,
        transparent 255deg,
        rgb(255 255 255 / 0.08) 325deg,
        rgb(255 255 255 / 0.14) 360deg
      ),
      repeating-radial-gradient(circle, rgb(255 255 255 / 0.055) 0 1px, transparent 1px 4px),
      radial-gradient(
        circle,
        #18181b 0 46%,
        #111114 48% 66%,
        #1a1a1f 68% 95%,
        #2a2a30 98%,
        #121215 100%
      );
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.18),
      inset 0 0 0 2.5px rgb(0 0 0 / 0.55),
      0 0 0 1px color-mix(in oklab, var(--text) 24%, transparent),
      0 22px 54px rgb(0 0 0 / 0.45);
  }

  .art[data-cover-shape="vinyl"] :global(.cover-button) {
    place-items: center;
  }

  .art[data-cover-shape="vinyl"] img {
    width: 50%;
    height: 50%;
    border-radius: 50%;
    box-shadow:
      0 0 0 2px rgb(0 0 0 / 0.6),
      0 0 0 3px rgb(255 255 255 / 0.12);
  }

  .art[data-cover-shape="vinyl"]::after {
    content: "";
    position: absolute;
    width: 7%;
    height: 7%;
    border-radius: 50%;
    background: radial-gradient(circle, var(--bg) 0 68%, rgb(0 0 0 / 0.55) 100%);
    box-shadow:
      0 0 0 1.5px rgb(0 0 0 / 0.55),
      0 0 0 2.5px rgb(255 255 255 / 0.25);
    pointer-events: none;
  }

  /* The cover follows the finger (`--swipe-x`, set by `swipe`); `translate`, because themes use
     `transform`. */
  :global(:root[data-platform="android"]:not([data-motion="reduced"])) .art {
    translate: var(--swipe-x, none);
  }

  .art:global(.swipe-release) {
    transition: translate 180ms ease;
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

  .link.album,
  .muted-album {
    align-self: flex-start;
    text-align: left;
    color: var(--text-muted);
  }

  .remote-device {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    max-width: 100%;
    padding: 4px 10px;
    border: 1px solid color-mix(in oklab, var(--accent-text) 45%, var(--border));
    border-radius: 999px;
    font-size: 12px;
    color: var(--accent-text);
    background: var(--bg-raised);
    text-align: left;
  }

  .remote-device.err {
    border-color: var(--border);
    color: var(--text-muted);
  }

  .remote-device span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .link:hover {
    text-decoration: underline;
  }

  /* "Played from" (gitea#124): discreet label, clickable name. */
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

  :global([data-theme="seaglass"][data-scheme="light"]) .signal {
    background: color-mix(in oklab, var(--album) 8%, rgb(252 255 254 / 0.62));
  }

  /* Studio: no blur, sharp grid, cover without a colored shadow. */
  :global([data-theme="studio"]) .art:where(:not([data-cover-shape])) {
    box-shadow: none;
    outline: 1px solid var(--border);
  }

  :global([data-theme="studio"]) .signal {
    border-radius: 0;
    backdrop-filter: none;
  }

  /* Android (gitea#146): no blur recomputed every frame under the animated signal path. */
  :global(:root[data-platform="android"]) .signal {
    backdrop-filter: none;
  }

  /* Atelier: magazine page, no blurred background. */
  :global([data-theme="atelier"]) .art:where(:not([data-cover-shape])) {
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

  /* gitea#195: everything down to play / pause fits above the phone's buttons. No "Now playing"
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

  :global(:root[data-platform="android"]) .link.album,
  :global(:root[data-platform="android"]) .muted-album {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  :global(:root[data-platform="android"]) .controls {
    gap: 12px;
    margin: 12px 0 8px;
  }

  :global(:root[data-platform="android"]) .controls.remote-controls :global(.volume) {
    width: 100%;
    max-width: 280px;
  }

  :global(:root[data-platform="android"]) .controls.remote-controls :global(.volume .track) {
    flex: 1;
    width: auto;
  }
</style>
