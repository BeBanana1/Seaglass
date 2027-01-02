<!-- On / off switch, alone: `SettingSwitch` for a whole row of Settings. The themes dress it by its class
     name (`.setting-switch`, `.knob`). -->
<script lang="ts">
  let {
    on,
    label,
    disabled = false,
    onclick,
  }: {
    on: boolean;
    /** Name read by screen readers. */
    label: string;
    disabled?: boolean;
    onclick: () => void;
  } = $props();
</script>

<button
  type="button"
  class="setting-switch"
  class:on
  role="switch"
  aria-checked={on}
  aria-label={label}
  {disabled}
  {onclick}
>
  <span class="knob"></span>
</button>

<style>
  .setting-switch {
    position: relative;
    flex-shrink: 0;
    width: 40px;
    height: 22px;
    border-radius: 999px;
    background: var(--bg-hover);
    box-shadow: inset 0 0 0 1px var(--border);
    transition: background var(--motion-fast);
  }

  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-muted);
    transition:
      transform var(--motion-fast),
      background var(--motion-fast);
  }

  .on {
    background: var(--accent);
  }

  .on .knob {
    transform: translateX(18px);
    background: var(--accent-contrast);
  }

  .setting-switch:disabled {
    opacity: 0.5;
    cursor: default;
  }

  /* Studio: sharp corners. */
  :global([data-theme="studio"]) .setting-switch,
  :global([data-theme="studio"]) .knob {
    border-radius: 0;
  }
</style>
