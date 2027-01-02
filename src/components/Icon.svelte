<script lang="ts" module>
  export type { IconName } from "../lib/icons";
</script>

<script lang="ts">
  import {
    isSolidOnly,
    resolveIcon,
    type IconFamily,
    type IconName,
    type IconWeight,
  } from "../lib/icons";
  import { iconFamily } from "../lib/stores/ui.svelte";

  let {
    name,
    size = 18,
    filled = false,
    family: asked,
  }: {
    name: IconName;
    size?: number;
    filled?: boolean;
    /** This weight rather than the one in use: a sample of it (#527). */
    family?: IconFamily;
  } = $props();

  const family = $derived(asked ?? iconFamily());
  // The transport (`play`, `pause`, `previous`, `next`) stays solid (`fill`) across all themes;
  // `back` stays open in the weight of the others.
  const weight = $derived<IconWeight>(
    isSolidOnly(name) || (filled && name !== "back") ? "fill" : family,
  );
  const layers = $derived(resolveIcon(weight, name, family));
</script>

<svg viewBox="0 0 256 256" width={size} height={size} aria-hidden="true">
  {#each layers as layer (layer)}
    <path d={layer.d} />
  {/each}
</svg>

<style>
  svg {
    display: block;
    fill: currentColor;
    flex-shrink: 0;
  }
</style>
