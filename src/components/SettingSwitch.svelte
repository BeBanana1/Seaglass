<!-- A setting that is on or off: name, explanation and switch. The whole row is the `<label>` of the
     switch, so a click anywhere on it counts. The themes dress it by its class name (`.setting-row`). -->
<script lang="ts">
  import Switch from "./Switch.svelte";

  let {
    label,
    hint,
    on,
    disabled = false,
    onclick,
  }: {
    label: string;
    hint: string;
    on: boolean;
    disabled?: boolean;
    onclick: () => void;
  } = $props();
</script>

<label class="setting-row">
  <span class="text">
    <span class="setting-label">{label}</span>
    <span class="hint">{hint}</span>
  </span>
  <Switch {label} {on} {disabled} {onclick} />
</label>

<style>
  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    max-width: 640px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .setting-label {
    font-weight: 500;
  }

  .hint {
    font-size: 12px;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
    background: transparent;
  }
</style>
