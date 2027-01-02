<script lang="ts">
  import { commands, type Repeat } from "../lib/ipc";
  import { player } from "../lib/stores/player.svelte";
  import {
    remoteControl,
    sendRemote,
    skipNext,
    skipPrevious,
  } from "../lib/stores/remoteControl.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { eggs } from "../lib/eggs/eggs.svelte";

  let { large = false }: { large?: boolean } = $props();

  const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };

  const isRemote = $derived(remoteControl.isComputer);
  const rv = $derived(remoteControl.view);
  const s = $derived(player.state);
  const hasTrack = $derived(isRemote ? !!rv?.now : !!s.track);
  const playing = $derived(
    isRemote
      ? !!rv?.now && !rv.paused && remoteControl.connection === "connected"
      : !s.paused && !s.idle,
  );
  const loading = $derived(
    isRemote
      ? remoteControl.connection === "connecting" || !!rv?.loading
      : s.loading || s.buffering,
  );
  const shuffle = $derived(isRemote ? !!rv?.shuffle : s.shuffle);
  const repeat = $derived(isRemote ? (rv?.repeat ?? "off") : s.repeat);
  const hasNext = $derived(isRemote ? !!rv?.hasNext : s.hasNext);
  const size = $derived(large ? 24 : 18);

  const failed = (e: unknown) => pushToast({ level: "error", message: String(e) });
  const toggleShuffle = () =>
    isRemote
      ? sendRemote({ kind: "shuffle", enabled: !shuffle })
      : commands.setShuffle(!shuffle).catch(failed);
  const togglePlay = () =>
    isRemote
      ? sendRemote({ kind: "setPaused", paused: !(rv?.paused ?? true) })
      : commands.togglePause().catch(failed);
  const cycleRepeat = () =>
    isRemote
      ? sendRemote({ kind: "repeat", mode: nextRepeat[repeat] })
      : commands.setRepeat(nextRepeat[s.repeat]).catch(failed);
</script>

<div class="transport" class:large>
  <button
    class="toggle"
    class:on={shuffle}
    onclick={toggleShuffle}
    aria-pressed={shuffle}
    disabled={isRemote && !rv}
    title={shuffle ? t.player.shuffleOn : t.player.shuffleOff}
  >
    <Icon name="shuffle" {size} />
  </button>
  <button onclick={skipPrevious} disabled={!hasTrack} title={t.player.previous}>
    <Icon name="previous" {size} />
  </button>
  <button
    class="play"
    onclick={togglePlay}
    disabled={!hasTrack}
    aria-label={playing ? t.player.pause : t.player.play}
    title={playing ? t.player.pauseHint : t.player.playHint}
  >
    {#if loading}
      <span class="spinner"></span>
    {:else}
      <Icon name={playing ? "pause" : "play"} {size} filled />
    {/if}
  </button>
  <button onclick={skipNext} disabled={!hasNext} title={t.player.next}>
    <Icon name="next" {size} />
  </button>
  <button
    class="toggle repeat"
    class:on={repeat !== "off"}
    onclick={cycleRepeat}
    disabled={isRemote && !rv}
    title={t.player.repeat[repeat]}
  >
    <Icon name="repeat" {size} />
    <!-- gitea#399: the same track 10 times in a row, the 1 becomes ∞. -->
    {#if repeat === "one"}<span class="one" class:infinite={eggs.infinite}>
        {eggs.infinite ? "∞" : "1"}
      </span>{/if}
  </button>
</div>

<style>
  .transport {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .transport.large {
    gap: 28px;
  }

  button {
    position: relative;
    display: grid;
    place-items: center;
    padding: 4px;
    color: var(--text-muted);
    transition:
      color var(--motion-fast),
      transform var(--motion-fast);
  }

  button:hover:not(:disabled) {
    color: var(--text);
  }

  button:active:not(:disabled) {
    transform: scale(0.92);
  }

  button:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .toggle.on,
  .toggle.on:hover {
    color: var(--accent-text);
  }

  .toggle.on::after {
    content: "";
    position: absolute;
    bottom: -4px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: currentColor;
  }

  .one.infinite {
    top: -5px;
    right: -8px;
    font-size: 12px;
  }

  /* Easter eggs (gitea#399). Search "play it again": the repeat blinks once. */
  :global(:root[data-egg="playItAgain"]) .repeat {
    animation: egg-blink 0.6s ease-in-out 2;
  }

  @keyframes egg-blink {
    50% {
      color: var(--accent-text);
      transform: scale(1.25);
    }
  }

  :global(:root[data-motion="reduced"][data-egg="playItAgain"]) .repeat {
    animation: none;
    color: var(--accent-text);
  }

  /* March 25th: the repeat ring glows red on hover, finely engraved. */
  :global(:root[data-date-egg="mountDoom"]) .repeat:hover {
    color: #ff6a2a;
    filter: drop-shadow(0 0 3px #ff4a1a) drop-shadow(0 0 1px #ffd36b);
  }

  .one {
    position: absolute;
    top: -3px;
    right: -5px;
    font-size: 9px;
    font-weight: 800;
  }

  .play {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    /* Not `--accent-contrast`: it follows the chosen accent, not this background (#565). */
    color: var(--bg);
    background: var(--text);
  }

  .play:hover:not(:disabled) {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .large .play {
    width: 64px;
    height: 64px;
  }

  .spinner {
    width: 16px;
    height: 16px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  :global([data-theme="studio"]:where(:not([data-controls]))) .play {
    border-radius: 0;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  :global([data-theme="studio"]:where(:not([data-controls]))) .play:hover:not(:disabled) {
    background: var(--accent-strong);
  }

  :global([data-theme="atelier"]) button {
    color: var(--text);
  }

  :global([data-theme="atelier"]) .toggle.on {
    color: var(--accent-text);
  }

  :global([data-theme="atelier"]:where(:not([data-controls]))) .play {
    color: var(--surface);
    background: var(--text);
  }
</style>
