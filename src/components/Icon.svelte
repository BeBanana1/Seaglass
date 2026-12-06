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
  // `play` stays solid (`fill`) across all themes; `back` uses `bold` in `duotone` so its
  // arrowhead never turns into a solid triangle (#181).
  const weight = $derived<IconWeight>(
    name === "back"
      ? family === "duotone"
        ? "bold"
        : family
      : filled || name === "play"
        ? "fill"
        : family,
  );
  const layers = $derived(resolveIcon(weight, name));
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
    opacity: var(--icon-duotone-opacity, 0.2);
  }
</style>
