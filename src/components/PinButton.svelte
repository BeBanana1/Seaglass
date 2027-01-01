<script lang="ts">
  import type { Pin } from "../lib/ipc";
  import { isPinned } from "../lib/stores/ui.svelte";
  import { pinActionLabel, switchPin } from "../lib/pins";
  import Icon from "./Icon.svelte";

  // Desktop: sidebar. Android: driving mode tiles (gitea#193), 8 at most.
  let { pin }: { pin: Pin } = $props();

  const pinned = $derived(isPinned(pin));
  const label = $derived(pinActionLabel(pin));
</script>

<button
  class="pin-button"
  class:pinned
  onclick={() => switchPin(pin)}
  title={label}
  aria-label={label}
  aria-pressed={pinned}
>
  <Icon name="pin" size={18} filled={pinned} />
</button>

<style>
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 37px;
    height: 37px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    color: var(--text-muted);
  }

  button:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  button.pinned {
    color: var(--accent-text);
  }
</style>
