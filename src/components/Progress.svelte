<script lang="ts">
  import { ArrowSeek } from "../lib/arrowSeek";
  import { commands } from "../lib/ipc";
  import { followPosition, player } from "../lib/stores/player.svelte";
  import {
    followRemotePosition,
    remoteControl,
    sendRemote,
  } from "../lib/stores/remoteControl.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { formatTime } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { eggs } from "../lib/eggs/eggs.svelte";
  import { stationClock } from "../lib/eggs/playback";

  const ENDING_SECONDS = 30;

  let { large = false }: { large?: boolean } = $props();

  let position = $state(0);
  /** Value being dragged: the bar no longer follows playback while it is held. */
  let dragging = $state<number | null>(null);
  /** An arrow key moves the bar: a single seek once it is released (#414). */
  const arrows = new ArrowSeek();
  /** Optimistic position kept after releasing in remote mode until SSE confirms or times out. */
  let pending = $state<number | null>(null);
  let pendingTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingBaseline = "";

  function clearPending() {
    pending = null;
    if (pendingTimer) {
      clearTimeout(pendingTimer);
      pendingTimer = null;
    }
  }

  $effect(() => () => {
    if (pendingTimer) clearTimeout(pendingTimer);
  });

  // Timer only during playback (gitea#88): once per second on Android (gitea#473), 4 Hz on desktop (#120).
  // The displayed time only changes every second, and the bar advances by a few pixels per
  // second. The themes style `.fill` by its width (gradients, Cassette reels): no compositor
  // animation here, unlike the Android mini player.
  $effect(() =>
    remoteControl.isComputer
      ? followRemotePosition((p) => (position = p), 1)
      : followPosition((p) => (position = p), 1),
  );

  const isRemote = $derived(remoteControl.isComputer);
  const rv = $derived(remoteControl.view);
  $effect(() => {
    const sig = `${rv?.now?.id ?? ""}:${rv?.position ?? ""}`;
    if (!isRemote || (pending !== null && sig !== pendingBaseline)) clearPending();
  });
  const s = $derived(player.state);
  const hasTrack = $derived(isRemote ? !!rv?.now : !!s.track);
  const trackId = $derived((isRemote ? rv?.now?.id : s.track?.id) ?? 0);
  const duration = $derived(isRemote ? (rv?.duration ?? 0) : s.duration);
  const shown = $derived(dragging ?? pending ?? position);
  /** August 1st (gitea#399): the bar follows the second hand of a station clock, stop included.
   *  Not while dragging, nor in the time displayed as digits. */
  const bar = $derived(
    dragging === null && pending === null && eggs.date === "swissDay"
      ? stationClock(position, duration)
      : shown,
  );
  const ratio = $derived(duration ? Math.min(bar / duration, 1) : 0);
  /** Part already in memory (gitea#453), as a lighter band under the progress. */
  const cachedRatio = $derived(
    !isRemote && s.track && duration ? Math.min(s.cached / duration, 1) : 0,
  );
  /** The time text only changes every second: no recomputation on every frame. */
  const shownText = $derived(formatTime(Math.floor(shown)));
  /** Last seconds of the track, when the next one is preloaded (same 30 s threshold as
   *  the actor): a simple marker the themes can show (Session, gitea#339). */
  const ending = $derived(duration > ENDING_SECONDS && duration - shown <= ENDING_SECONDS);

  function onKeydown(e: KeyboardEvent) {
    const playing = { position: shown, duration, track: trackId };
    const to = arrows.press(e, playing, performance.now());
    if (to !== null) dragging = to;
  }

  function onKeyup(e: KeyboardEvent) {
    const to = arrows.release(e, trackId, performance.now());
    if (to !== null) void seekTo(to);
  }

  /** Tab pressed before the arrow is released: the bar stays where it led. */
  function onBlur() {
    const to = arrows.leave(trackId, performance.now());
    if (to !== null) void seekTo(to);
    else dragging = null;
  }

  // Another track starts while the bar or an arrow is held: it led to a position of the one before.
  $effect(() => {
    void trackId;
    arrows.forget();
    dragging = null;
  });

  async function seekTo(value: number) {
    dragging = null;
    if (remoteControl.isComputer) {
      pendingBaseline = `${rv?.now?.id ?? ""}:${rv?.position ?? ""}`;
      pending = value;
      if (pendingTimer) clearTimeout(pendingTimer);
      pendingTimer = setTimeout(clearPending, 1500);
      const ok = await sendRemote({ kind: "seek", seconds: value });
      if (!ok) clearPending();
    } else {
      await commands.seek(value).catch((e) => pushToast({ level: "error", message: String(e) }));
    }
  }
</script>

<div class="progress" class:large class:ending>
  <span class="time mono">{shownText}</span>
  <div class="track" style:--ratio={ratio} style:--cached={cachedRatio}>
    <div class="cached"></div>
    <div class="fill"></div>
    <input
      type="range"
      min="0"
      max={duration || 1}
      step="0.1"
      value={bar}
      disabled={!hasTrack || !duration}
      aria-label={t.player.position}
      aria-valuetext={t.player.positionOf(shownText, formatTime(duration))}
      oninput={(e) => (dragging = e.currentTarget.valueAsNumber)}
      onchange={(e) => {
        arrows.forget();
        void seekTo(e.currentTarget.valueAsNumber);
      }}
      onkeydown={onKeydown}
      onkeyup={onKeyup}
      onpointercancel={() => (dragging = null)}
      onblur={onBlur}
    />
  </div>
  <span class="time mono">{formatTime(duration)}</span>
</div>

<style>
  .progress {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
  }

  .time {
    min-width: 42px;
    font-size: 11px;
    color: var(--text-muted);
    text-align: center;
  }

  .track {
    position: relative;
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: var(--border);
    box-shadow: var(--shadow-inset);
  }

  .large .track {
    height: 6px;
    border-radius: 3px;
  }

  /* In-memory cache (gitea#453): discreet, the progress goes over it. */
  .cached {
    position: absolute;
    inset: 0 auto 0 0;
    width: calc(var(--cached) * 100%);
    border-radius: inherit;
    background: color-mix(in oklab, var(--text) 22%, transparent);
    transition: width var(--motion-fast);
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    width: calc(var(--ratio) * 100%);
    border-radius: inherit;
    background: var(--accent);
    box-shadow: 0 0 12px color-mix(in oklab, var(--accent) 60%, transparent);
  }

  input {
    position: absolute;
    inset: -8px 0;
    width: 100%;
    margin: 0;
    appearance: none;
    background: transparent;
    cursor: pointer;
  }

  /* Android (#277): a hit area a finger can find, and a drag the page does not take over
     (that ended the gesture without a seek, and the bar stayed where the finger left it). */
  :global(:root[data-platform="android"]) input {
    inset: -16px 0;
    touch-action: none;
  }

  input::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--text);
    opacity: 0;
    transition: opacity var(--motion-fast);
  }

  .progress:hover input::-webkit-slider-thumb,
  input:focus-visible::-webkit-slider-thumb {
    opacity: 1;
  }

  input:disabled {
    cursor: default;
  }

  :global([data-theme="studio"]:where(:not([data-controls]))) .track {
    border-radius: 0;
    background: linear-gradient(90deg, var(--border) 2px, transparent 0) 0 0 / 4px 100%;
  }

  :global([data-theme="studio"]:where(:not([data-controls]))) .cached {
    border-radius: 0;
    background: linear-gradient(
        90deg,
        color-mix(in oklab, var(--text) 35%, transparent) 2px,
        transparent 0
      )
      0 0 / 4px 100%;
  }

  :global([data-theme="studio"]:where(:not([data-controls]))) .fill {
    border-radius: 0;
    box-shadow: none;
    background: linear-gradient(90deg, var(--accent) 2px, transparent 0) 0 0 / 4px 100%;
  }

  :global([data-theme="atelier"]:where(:not([data-controls]))) .track {
    height: 2px;
  }

  :global([data-theme="atelier"]:where(:not([data-controls]))) .fill {
    box-shadow: none;
    background: var(--text);
  }
</style>
