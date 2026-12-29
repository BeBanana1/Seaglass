<script lang="ts" module>
  export type { IconName } from "../lib/icons";
</script>

<script lang="ts">
  import { isSolidOnly, resolveIcon, type IconName, type IconWeight } from "../lib/icons";
  import { ui } from "../lib/stores/ui.svelte";
  import { iconFamilyOf } from "../lib/themes";

  let {
    name,
    size = 18,
    filled = false,
  }: { name: IconName; size?: number; filled?: boolean } = $props();

  const family = $derived(iconFamilyOf(ui.settings.theme));
  // The transport (`play`, `pause`, `previous`, `next`) and `sparkle` stay solid (`fill`) across all
  // themes; `back` stays open in the theme weight.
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
