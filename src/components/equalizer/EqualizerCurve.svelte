<script lang="ts">
  // Frequency response curve of an equalizer profile (gitea#428).
  import type { EqProfile } from "../../lib/ipc";
  import { response } from "../../lib/eqCurve";
  import { t } from "../../lib/i18n.svelte";

  let { profile }: { profile: EqProfile } = $props();

  // Curve: 600 × 160, from +15 to −15 dB.
  const W = 600;
  const H = 160;
  const DB = 15;
  const GRID_HZ = [100, 1000, 10_000];
  const x = (hz: number) => (Math.log10(hz / 20) / 3) * W;
  const y = (db: number) => H / 2 - (Math.max(-DB, Math.min(DB, db)) / DB) * (H / 2);
  const curve = $derived(
    response(profile)
      .map(([hz, db], i) => `${i ? "L" : "M"}${x(hz).toFixed(1)},${y(db).toFixed(1)}`)
      .join(" "),
  );
</script>

<svg
  class="eq-curve"
  viewBox="0 0 {W} {H}"
  role="img"
  aria-label={t.equalizer.curve}
  preserveAspectRatio="none"
>
  <line class="eq-zero" x1="0" x2={W} y1={y(0)} y2={y(0)} />
  {#each GRID_HZ as hz (hz)}
    <line class="eq-grid" x1={x(hz)} x2={x(hz)} y1="0" y2={H} />
  {/each}
  <path class="eq-line" d={curve} />
</svg>

<style>
  .eq-curve {
    width: 100%;
    height: 140px;
    border-radius: var(--radius);
    background: var(--bg-hover);
  }

  .eq-zero,
  .eq-grid {
    stroke: var(--border);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }

  .eq-grid {
    stroke-dasharray: 3 4;
  }

  .eq-line {
    fill: none;
    stroke: var(--accent-text);
    stroke-width: 2;
    vector-effect: non-scaling-stroke;
  }
</style>
