<script lang="ts" module>
  export type { IconName } from "../lib/icons";
</script>

<script lang="ts">
  import { resolveIcon, type IconName, type IconWeight } from "../lib/icons";
  import { ui } from "../lib/stores/ui.svelte";
  import { iconFamilyOf } from "../lib/themes";

  let {
    name,
    size = 18,
    filled = false,
  }: { name: IconName; size?: number; filled?: boolean } = $props();

  const family = $derived(iconFamilyOf(ui.settings.theme));
  // `play` and `pause` stay solid (`fill`) across all themes; `back` stays open in the theme
  // weight (`duotone` maps `back` to `bold` directly in `duotone.ts`).
  const weight = $derived<IconWeight>(
    name === "play" || name === "pause" || (filled && name !== "back") ? "fill" : family,
  );
  const layers = $derived(resolveIcon(weight, name, family));
</script>

<svg viewBox="0 0 256 256" width={size} height={size} aria-hidden="true">
  {#each layers as layer (layer)}
    <path d={layer.d} class:tone={layer.tone} />
  {/each}
</svg>

<style>
  svg {
    display: block;
    fill: currentColor;
    flex-shrink: 0;
  }

  .tone {
    fill: var(--icon-duotone-fill, currentColor);
    opacity: var(--icon-duotone-opacity, 0.2);
  }
</style>
