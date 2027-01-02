<!-- One choice among a few, side by side in a pill. The themes dress it by its class names
     (`.cache-sizes`, `.cache-size`: the size of the cache was the first one). Keyboard: `radioKeys`. -->
<script lang="ts" generics="T extends string | number | null">
  import type { Snippet } from "svelte";
  import { radioKeys } from "../lib/radioKeys";

  let {
    options,
    value,
    label,
    labelledby,
    disabled = false,
    look = "figures",
    tight = false,
    wrap = false,
    text,
    name,
    hint,
    lang,
    icon,
    onchange,
  }: {
    options: readonly T[];
    /** `null` (unless it is an option) or `undefined`: not known yet, or none of them. */
    value: NoInfer<T> | null | undefined;
    /** Name of the group, unless an element on the page already is (`labelledby`). */
    label?: string;
    labelledby?: string;
    disabled?: boolean;
    /** `figures`: fixed-width font and a same minimum width; `words`: running text. */
    look?: "figures" | "words";
    /** Narrower buttons: many choices on a phone row, or little room. */
    tight?: boolean;
    wrap?: boolean;
    text: (option: T) => string;
    /** When the text alone does not say it ("∞"). */
    name?: (option: T) => string | undefined;
    hint?: (option: T) => string | undefined;
    lang?: (option: T) => string | undefined;
    icon?: Snippet<[T]>;
    onchange: (option: T) => void;
  } = $props();
</script>

<div
  class="cache-sizes"
  class:wrap
  role="radiogroup"
  aria-label={label}
  aria-labelledby={labelledby}
  {@attach radioKeys}
>
  {#each options as option (option)}
    <button
      type="button"
      class={["cache-size", look, { tight, "with-icon": icon }]}
      class:selected={value === option}
      role="radio"
      aria-checked={value === option}
      aria-label={name?.(option)}
      title={hint?.(option)}
      lang={lang?.(option)}
      {disabled}
      onclick={() => onchange(option)}
    >
      {@render icon?.(option)}
      {text(option)}
    </button>
  {/each}
</div>

<style>
  .cache-sizes {
    display: inline-flex;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
  }

  .wrap {
    flex-wrap: wrap;
  }

  .cache-size {
    min-width: 76px;
    padding: 6px 14px;
    border-radius: var(--radius-pill);
    font-family: var(--font-mono);
    font-size: 13px;
    color: var(--text-muted);
  }

  .cache-size.tight {
    min-width: 32px;
    padding: 6px 10px;
  }

  .cache-size.words {
    min-width: 0;
    font-family: inherit;
  }

  .cache-size.with-icon {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .cache-size:hover:not(:disabled) {
    color: var(--text);
    background: var(--bg-hover);
  }

  .cache-size.selected {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .cache-size.selected:hover:not(:disabled) {
    color: var(--accent-contrast);
    background: var(--accent-strong);
  }
</style>
