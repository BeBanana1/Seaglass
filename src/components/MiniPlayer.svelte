<script lang="ts">
  // Android mini-player (gitea#24), above the bottom navigation: a tap opens
  // "Now playing" full screen, where the other controls are.
  // No progress bar (gitea#473, gitea#480): a moving bar forces the WebView to recompose
  // the page, 4 times per second with a timer (24% of a core during playback on the S21),
  // on every screen refresh with a compositor animation (98%). The
  // position is read in "Now playing", as in the TIDAL app.
  // A swipe to the left or right changes track (#439).
  import { commands } from "../lib/ipc";
  import { player } from "../lib/stores/player.svelte";
  import { handoff, openDeviceMenu } from "../lib/stores/handoff.svelte";
  import {
    remoteControl,
    sendRemote,
    skipNext,
    skipPrevious,
  } from "../lib/stores/remoteControl.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { swipe } from "../lib/swipe";
  import { coverSmall, fullTitle } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import LikeButton from "./LikeButton.svelte";
  import SuggestionMark from "./SuggestionMark.svelte";
  import { open } from "../lib/actions";

  let { onOpenNowPlaying }: { onOpenNowPlaying: () => void } = $props();
  let deviceButton = $state<HTMLButtonElement>();

  const isRemote = $derived(remoteControl.isComputer);
  const rv = $derived(remoteControl.view);
  const track = $derived(isRemote ? remoteControl.currentTrack : player.currentTrack);
  const playing = $derived(isRemote ? remoteControl.playing : player.playing);
  const s = $derived(player.state);
  const loading = $derived(
    isRemote
      ? remoteControl.connection === "connecting" || !!rv?.loading
      : s.loading || s.buffering,
  );
  const hasNext = $derived(isRemote ? !!rv?.hasNext : s.hasNext);

  function togglePause() {
    if (isRemote) void sendRemote({ kind: "setPaused", paused: !(rv?.paused ?? true) });
    else
      void commands.togglePause().catch((e) => pushToast({ level: "error", message: String(e) }));
  }
</script>

{#if track}
  <div
    class="mini-player panel swipeable"
    class:remote={isRemote}
    use:swipe={{
      enabled: true,
      left: hasNext ? skipNext : undefined,
      right: skipPrevious,
      after: "through",
      key: track.id,
    }}
  >
    <div class="mini-track">
      <button class="mini-open" onclick={onOpenNowPlaying} aria-label={t.player.openNowPlaying}>
        <span class="mini-cover">
          {#if track.album.coverUrl}<img src={coverSmall(track.album)} alt="" />{/if}
        </span>
        <span class="mini-meta">
          <span class="mini-title">{fullTitle(track)}</span>
          <span class="mini-artist">
            <SuggestionMark />{track.artists.map((a) => a.name).join(", ")}
          </span>
        </span>
      </button>
    </div>
    <LikeButton {track} size={20} />
    {#if handoff.linked || isRemote}
      <button
        class="mini-device"
        class:active={isRemote}
        bind:this={deviceButton}
        disabled={handoff.busy}
        onclick={() =>
          deviceButton &&
          openDeviceMenu(deviceButton, {
            onSelectComputer: onOpenNowPlaying,
          })}
        aria-label={t.handoff.devices}
        aria-haspopup="menu"
      >
        <Icon name="devices" size={18} />
      </button>
    {/if}
    <button
      class="mini-play"
      onclick={togglePause}
      aria-label={playing ? t.player.pause : t.player.play}
    >
      {#if loading}
        <span class="spinner"></span>
      {:else}
        <Icon name={playing ? "pause" : "play"} size={24} filled />
      {/if}
    </button>
    <button class="mini-next" onclick={skipNext} disabled={!hasNext} aria-label={t.player.next}>
      <Icon name="next" size={20} />
    </button>
  </div>
{:else if isRemote}
  <div class="mini-player panel remote">
    <button class="mini-open" onclick={onOpenNowPlaying} aria-label={t.player.openNowPlaying}>
      <span class="mini-cover blind"><Icon name="devices" size={22} /></span>
      <span class="mini-meta">
        <span class="mini-title">{t.handoff.computer(remoteControl.host ?? "")}</span>
        <span class="mini-artist">
          {remoteControl.connection === "connecting"
            ? t.handoff.connecting
            : (remoteControl.error ?? t.handoff.remoteEmpty)}
        </span>
      </span>
    </button>
    <button
      class="mini-device active"
      bind:this={deviceButton}
      disabled={handoff.busy}
      onclick={() =>
        deviceButton &&
        openDeviceMenu(deviceButton, {
          onSelectComputer: onOpenNowPlaying,
        })}
      aria-label={t.handoff.devices}
      aria-haspopup="menu"
    >
      <Icon name="devices" size={18} />
    </button>
  </div>
{:else if s.blindTest}
  <!-- Blind test (gitea#434): title hidden, a tap goes back to the game. -->
  <div class="mini-player panel">
    <button class="mini-open" onclick={() => open({ name: "blindTest" })}>
      <span class="mini-cover blind"><Icon name="game" size={22} /></span>
      <span class="mini-meta"><span class="mini-title">{t.blindTest.inProgress}</span></span>
    </button>
  </div>
{/if}

<style>
  .mini-cover.blind {
    display: grid;
    place-items: center;
    color: var(--accent-text);
  }

  .mini-player {
    position: relative;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px;
    overflow: hidden;
  }

  .mini-open {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 0;
    text-align: left;
  }

  /* The cover and the title follow the finger (`--swipe-x`, set by `swipe`), not the buttons:
     cut at the edge of their own area, they never pass over them. */
  .mini-track {
    display: flex;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }

  /* Inside, or the area would cut the ring. */
  .mini-track .mini-open:focus-visible {
    outline-offset: -2px;
  }

  .mini-player.swipeable {
    touch-action: pan-y;
  }

  :global(:root:not([data-motion="reduced"])) .mini-player.swipeable .mini-open {
    translate: var(--swipe-x, none);
  }

  .mini-player:global(.swipe-release) .mini-open {
    transition: translate 180ms ease;
  }

  .mini-cover {
    flex-shrink: 0;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-cover, 6px);
    overflow: hidden;
    background: var(--bg-raised);
  }

  .mini-cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .mini-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .mini-title,
  .mini-artist {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .mini-title {
    font-weight: 600;
  }

  .mini-artist {
    font-size: 12px;
    color: var(--text-muted);
  }

  .mini-device {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 36px;
    height: 44px;
    color: var(--text-muted);
  }

  .mini-device.active {
    color: var(--accent-text);
  }

  .mini-play,
  .mini-next {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 40px;
    height: 44px;
  }

  .mini-next {
    width: 36px;
  }

  .mini-next:disabled {
    opacity: 0.35;
  }

  .spinner {
    width: 20px;
    height: 20px;
    border: 2px solid var(--border);
    border-top-color: var(--accent-text);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
