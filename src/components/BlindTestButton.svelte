<script lang="ts">
  // "Blind test" button of the headers (gitea#434): remembers the list and opens the game
  // page. Hidden below `BLIND_MIN_TRACKS` tracks.
  import type { TrackId } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import { platform } from "../lib/platform.svelte";
  import { open } from "../lib/actions";
  import { BLIND_MIN_TRACKS, blindTest } from "../lib/stores/blindTest.svelte";
  import Icon from "./Icon.svelte";

  let { title, trackIds }: { title: string; trackIds: TrackId[] } = $props();

  function start() {
    blindTest.pool = { title, trackIds: [...trackIds] };
    open({ name: "blindTest" });
  }
</script>

{#if trackIds.length >= BLIND_MIN_TRACKS}
  <button
    class="blind-test-button"
    onclick={start}
    title={t.blindTest.start}
    aria-label={platform.mobile ? t.blindTest.start : undefined}
  >
    <!-- Icon alone on a phone: the text would push the header's buttons to one more row. -->
    <Icon name="game" size={18} />
    {#if !platform.mobile}{t.blindTest.title}{/if}
  </button>
{/if}

<style>
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 37px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-weight: 600;
    color: var(--text-muted);
    clip-path: var(--control-clip);
  }

  button:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  /* Android: 44 px touch target, like the other header buttons. */
  :global(:root[data-platform="android"]) button {
    width: 44px;
    height: 44px;
    padding: 0;
  }
</style>
