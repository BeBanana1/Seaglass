<script lang="ts">
  // Band sliders of an equalizer profile (#364): one vertical slider per filter, from bass to
  // treble, setting its gain. The gain goes to `draft` at every step, which makes it heard, and is saved on release.
  import { onMount } from "svelte";
  import type { EqFilter } from "../../lib/ipc";
  import { bandGain, bandLabel, byFrequency, sliderReach } from "../../lib/eqBands";
  import { gainLabel } from "../../lib/format";
  import type { GainDraft } from "../../lib/gainDraft.svelte";
  import { num, t } from "../../lib/i18n.svelte";

  let {
    filters,
    saved,
    draft,
    disabled = false,
  }: {
    /** Filters shown, with the gains being set. */
    filters: EqFilter[];
    /** Filters of the profile. */
    saved: EqFilter[];
    draft: GainDraft;
    disabled?: boolean;
  } = $props();

  const bands = $derived(byFrequency(filters));
  // Never narrower again: the scale would change under a slider brought back below 12 dB.
  let widest = 0;
  const reach = $derived((widest = Math.max(widest, sliderReach(filters))));

  /** Held by a finger or the mouse: saved on release; otherwise the keyboard, saved a bit later. */
  let held = false;

  function onChange() {
    if (held) void draft.saveNow();
    else draft.saveSoon();
    held = false;
  }

  function reset(index: number) {
    if (filters[index].gain === 0 && saved[index]?.gain === 0) return;
    draft.set(saved, index, 0);
    void draft.saveNow();
  }

  // Double tap: a slider keeps touches for itself, so a finger never sends `dblclick`.
  const DOUBLE_TAP_MS = 300;
  /** A finger drifts a little during a tap, enough to change the gain by one or two steps. */
  const TAP_DRIFT_PX = 10;
  let down: { id: number; x: number; y: number } | null = null;
  let tap: { index: number; at: number } | null = null;

  function onPointerDown(e: PointerEvent) {
    held = true;
    down = { id: e.pointerId, x: e.clientX, y: e.clientY };
  }

  function onPointerCancel() {
    held = false;
    tap = null;
    void draft.saveNow();
  }

  function onPointerUp(e: PointerEvent, index: number) {
    if (e.pointerType !== "touch") return;
    const still =
      down?.id === e.pointerId && Math.hypot(e.clientX - down.x, e.clientY - down.y) < TAP_DRIFT_PX;
    const second = still && tap?.index === index && e.timeStamp - tap.at < DOUBLE_TAP_MS;
    tap = still && !second ? { index, at: e.timeStamp } : null;
    if (second) reset(index);
  }

  // WebKitGTK (Linux) keeps form controls horizontal whatever `writing-mode` says: the sliders
  // are turned with a transform there. Not everywhere: Chromium would then refuse a finger, whose
  // vertical move does not follow a horizontal slider.
  let root: HTMLDivElement;
  let turned = $state(false);
  onMount(() => {
    const input = root.querySelector("input");
    turned = input !== null && getComputedStyle(input).writingMode === "horizontal-tb";
  });

  const name = (f: EqFilter) => t.equalizer.band(f.kind, num(Math.round(f.freq)));
  /** Place of a gain on the slider, from 0 (bottom) to 1. */
  const place = (gain: number) => (gain + reach) / (2 * reach);
</script>

<div class="eq-sliders" class:turned bind:this={root}>
  <div class="eq-scale" aria-hidden="true">
    <span>{bandGain(reach)}</span>
    <span>0</span>
    <span>{bandGain(-reach)}</span>
  </div>
  <div class="eq-bands" role="group" aria-label={t.equalizer.bands}>
    {#each bands as { filter, index } (index)}
      <div
        class="eq-band"
        class:flat={filter.gain === 0}
        title={t.equalizer.bandHint(name(filter))}
      >
        <span class="eq-band-gain" aria-hidden="true">{bandGain(filter.gain)}</span>
        <div
          class="eq-fader"
          style:--from={Math.min(place(filter.gain), 0.5)}
          style:--span={Math.abs(place(filter.gain) - 0.5)}
        >
          <div class="eq-groove"></div>
          <div class="eq-level"></div>
          <input
            type="range"
            min={-reach}
            max={reach}
            step="0.5"
            value={filter.gain}
            {disabled}
            aria-label={name(filter)}
            aria-valuetext={gainLabel(filter.gain)}
            aria-orientation="vertical"
            onpointerdown={onPointerDown}
            onpointerup={(e) => onPointerUp(e, index)}
            onkeydown={() => (held = false)}
            oninput={(e) => draft.set(saved, index, e.currentTarget.valueAsNumber)}
            onchange={onChange}
            ondblclick={() => reset(index)}
            onpointercancel={onPointerCancel}
            onblur={() => void draft.saveNow()}
          />
        </div>
        <span class="eq-band-freq" aria-hidden="true">{bandLabel(filter.freq)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .eq-sliders {
    --eq-height: 168px;
    --eq-cap: 12px;
    /* What shows of the cap, smaller than what takes the finger on Android. */
    --eq-face: 12px;
    --eq-text: 18px;
    --eq-band: 32px;
    --eq-cap-width: 24px;
    display: flex;
    gap: 6px;
  }

  :global(:root[data-platform="android"]) .eq-sliders {
    --eq-height: 220px;
    --eq-cap: 36px;
    --eq-face: 16px;
  }

  .eq-scale,
  .eq-band-gain,
  .eq-band-freq {
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: var(--eq-text);
    color: var(--text-muted);
  }

  /* Facing the middle of the caps at the top, at 0 and at the bottom. */
  .eq-scale {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    flex-shrink: 0;
    height: calc(var(--eq-height) + var(--eq-text) - var(--eq-cap));
    margin-top: calc(var(--eq-text) / 2 + var(--eq-cap) / 2);
    text-align: right;
  }

  /* More bands than the width allows (long profiles): the row scrolls sideways. */
  .eq-bands {
    display: flex;
    flex: 1;
    min-width: 0;
    overflow-x: auto;
  }

  .eq-band {
    display: flex;
    flex: 1 0 var(--eq-band);
    flex-direction: column;
    text-align: center;
  }

  .eq-band:not(.flat) .eq-band-gain {
    color: var(--text);
  }

  .eq-band:hover .eq-band-freq,
  .eq-band:focus-within .eq-band-freq {
    color: var(--text);
  }

  .eq-fader {
    position: relative;
    height: var(--eq-height);
    container-type: size;
  }

  /* 0 dB, a single line across the bands. */
  .eq-fader::before {
    content: "";
    position: absolute;
    inset: 50% 0 auto;
    border-top: 1px solid var(--border);
  }

  .eq-groove,
  .eq-level {
    position: absolute;
    left: 50%;
    width: 4px;
    border-radius: 2px;
    transform: translateX(-50%);
  }

  .eq-groove {
    inset-block: calc((var(--eq-cap) - var(--eq-face)) / 2);
    background: var(--border);
  }

  /* From 0 dB to the middle of the cap, which travels over the height less its own. */
  .eq-level {
    bottom: calc(var(--eq-cap) / 2 + var(--from) * (100% - var(--eq-cap)));
    height: calc(var(--span) * (100% - var(--eq-cap)));
    background: var(--accent);
  }

  /* The whole column takes the pointer, not only the cap. */
  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    writing-mode: vertical-lr;
    direction: rtl;
    appearance: none;
    background: transparent;
    cursor: pointer;
    /* A sideways move scrolls the bands, a vertical one moves the slider, never the page. */
    touch-action: pan-x;
  }

  .turned input {
    inset: 50% auto auto 50%;
    width: 100cqh;
    height: 100cqw;
    direction: ltr;
    transform: translate(-50%, -50%) rotate(-90deg);
  }

  input:disabled {
    cursor: default;
    opacity: 0.5;
  }

  input::-webkit-slider-thumb {
    appearance: none;
    width: var(--eq-cap-width);
    height: var(--eq-cap);
    border: 1px solid var(--bg);
    border-radius: min(4px, var(--radius));
    background: linear-gradient(var(--bg), var(--bg)) center / 12px 2px no-repeat var(--text);
  }

  .turned input::-webkit-slider-thumb {
    width: var(--eq-cap);
    height: var(--eq-cap-width);
    background-size: 2px 12px;
  }

  input:not(:disabled):hover::-webkit-slider-thumb,
  input:focus-visible::-webkit-slider-thumb {
    background-color: var(--accent);
  }

  input:focus-visible {
    outline-offset: -1px;
  }

  /* Touch: only the caps take the finger. The sliders cover the width of the page: scrolling it
     from there would otherwise set a gain. */
  :global(:root[data-platform="android"]) input {
    pointer-events: none;
  }

  :global(:root[data-platform="android"]) input::-webkit-slider-thumb {
    pointer-events: auto;
    border: solid transparent;
    border-width: calc((var(--eq-cap) - var(--eq-face)) / 2) 2px;
    /* The corners of the cap itself, whatever the theme: those of the border around it added. */
    border-radius: calc(2px + min(4px, var(--radius))) /
      calc((var(--eq-cap) - var(--eq-face)) / 2 + min(4px, var(--radius)));
    background-clip: padding-box;
  }

  /* Phone: ten bands fit in 360 px without scrolling. The gains above are enough of a scale. */
  @media (max-width: 480px) {
    .eq-sliders {
      --eq-band: 27px;
      --eq-cap-width: 26px;
    }

    .eq-scale {
      display: none;
    }

    .eq-band-gain,
    .eq-band-freq {
      font-family: inherit;
      font-size: 10px;
      font-variant-numeric: tabular-nums;
    }
  }
</style>
