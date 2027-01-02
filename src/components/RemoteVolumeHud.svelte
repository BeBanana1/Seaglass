<!-- Compact floating volume pill when Android hardware volume keys adjust the linked PC (#192). -->
<script lang="ts">
  import { onMount } from "svelte";
  import { events } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  const HIDE_AFTER_MS = 1500;

  let visible = $state(false);
  let level = $state(100);
  let timer: ReturnType<typeof setTimeout> | null = null;

  const icon: IconName = $derived(level === 0 ? "volumeMute" : level < 50 ? "volumeLow" : "volume");

  function show(next: number) {
    level = Math.max(0, Math.min(100, Math.round(next)));
    visible = true;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      visible = false;
      timer = null;
    }, HIDE_AFTER_MS);
  }

  onMount(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    events
      .onRemoteVolumeStep((next) => {
        if (alive) show(next);
      })
      .then((unlisten) => {
        if (alive) stop = unlisten;
        else unlisten();
      });
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
      stop?.();
    };
  });
</script>

<span class="sr-only" role="status" aria-live="polite">
  {visible ? t.handoff.computerVolume(level) : ""}
</span>
{#if visible}
  <div class="remote-volume-hud" aria-hidden="true">
    <Icon name={icon} size={18} />
    <div class="track">
      <div class="fill" style="width: {level}%"></div>
    </div>
    <span class="pct">{t.format.percent(level)}</span>
  </div>
{/if}

<style>
  /* Sits above the mini-player and bottom navigation (matching Toasts on Android), and drops
     near the bottom edge when "Now playing" covers the shell. Never captures taps. */
  .remote-volume-hud {
    position: fixed;
    left: 50%;
    bottom: max(calc(var(--safe-bottom) + 140px), calc(var(--keyboard-inset, 0px) + 12px));
    z-index: 61;
    display: flex;
    align-items: center;
    gap: 10px;
    width: min(240px, calc(100vw - 48px));
    padding: 10px 14px;
    border: var(--dialog-border);
    border-radius: var(--popover-radius);
    color: var(--text);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--popover-shadow);
    font-size: 13px;
    transform: translateX(-50%);
    pointer-events: none;
  }

  :global(:root:has(.now-playing)) .remote-volume-hud {
    bottom: max(calc(var(--safe-bottom) + 20px), calc(var(--keyboard-inset, 0px) + 12px));
  }

  .track {
    position: relative;
    flex: 1;
    height: 4px;
    border-radius: 999px;
    background: var(--border);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }

  .pct {
    min-width: 34px;
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  :global([data-theme="studio"]) .remote-volume-hud,
  :global([data-theme="studio"]) .track {
    border-radius: 0;
  }
</style>
