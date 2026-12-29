<script lang="ts">
  // Whole number of a setting: − and + (easier than a keyboard on a phone), or typed.
  import { t } from "../lib/i18n.svelte";
  import { typedInteger } from "../lib/typedInteger";
  import Icon from "./Icon.svelte";

  let {
    value,
    min,
    max,
    label,
    disabled = false,
    onchange,
  }: {
    value: number;
    min: number;
    max: number;
    label: string;
    disabled?: boolean;
    /** Saves the number; `value` follows if that worked. */
    onchange: (value: number) => Promise<void>;
  } = $props();

  /** Chosen, not saved yet: shown at once, and the next click counts from it. */
  let draft = $state<number | null>(null);
  const shown = $derived(draft ?? value);
  let saving = false;

  /** One save at a time, so that quick clicks end on the last number. */
  async function choose(next: number) {
    draft = next;
    if (saving) return;
    saving = true;
    let saved = value;
    try {
      while (draft !== saved) {
        saved = draft;
        await onchange(saved);
      }
    } finally {
      saving = false;
      draft = null;
    }
  }

  function onTyped(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const typed = typedInteger(input.value, min, max);
    if (typed !== null) void choose(typed);
    // Out of bounds or unreadable: the field shows the number kept.
    input.value = String(typed ?? shown);
  }
</script>

<!-- Same classes as the choices of the settings (theme styles included). -->
<div class="cache-sizes number-stepper" role="group" aria-label={label}>
  <button
    type="button"
    class="cache-size"
    aria-label={t.common.decrease}
    disabled={disabled || shown <= min}
    onclick={() => choose(shown - 1)}
  >
    <Icon name="remove" size={16} />
  </button>
  <input
    type="number"
    inputmode="numeric"
    aria-label={label}
    {min}
    {max}
    value={shown}
    {disabled}
    onchange={onTyped}
  />
  <button
    type="button"
    class="cache-size"
    aria-label={t.common.increase}
    disabled={disabled || shown >= max}
    onclick={() => choose(shown + 1)}
  >
    <Icon name="add" size={16} />
  </button>
</div>

<style>
  .cache-sizes {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
  }

  .cache-size {
    display: grid;
    place-items: center;
    width: 36px;
    height: 30px;
    border-radius: var(--radius-pill);
    color: var(--text-muted);
  }

  .cache-size:hover:not(:disabled) {
    color: var(--text);
    background: var(--bg-hover);
  }

  .cache-size:disabled {
    opacity: 0.4;
    cursor: default;
  }

  input {
    width: 40px;
    padding: 4px 0;
    border: none;
    border-radius: var(--radius);
    font-family: var(--font-mono);
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: var(--text);
    background: transparent;
    appearance: textfield;
  }

  input::-webkit-inner-spin-button,
  input::-webkit-outer-spin-button {
    margin: 0;
    appearance: none;
  }

  :global([data-platform="android"]) .cache-size {
    width: 44px;
    height: 40px;
  }

  :global([data-theme="studio"]) .cache-sizes,
  :global([data-theme="studio"]) .cache-size {
    border-radius: 0;
  }
</style>
