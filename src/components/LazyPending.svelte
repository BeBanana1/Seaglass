<!-- In place of a view whose code is not there yet (`app/lazyViews.svelte.ts`): nothing at first, since it
     comes from the app itself and takes a moment at most, then "Loading…", or the error and a retry. -->
<script lang="ts">
  import type { LazyView } from "../app/lazyViews.svelte";
  import { t } from "../lib/i18n.svelte";

  let { view }: { view: LazyView } = $props();

  // Nothing flickers on a fast page (gitea#152).
  const LOADING_DELAY_MS = 300;
  let slow = $state(false);
  $effect(() => {
    const timer = setTimeout(() => (slow = true), LOADING_DELAY_MS);
    return () => clearTimeout(timer);
  });
</script>

{#if view.error !== null}
  <div class="pending" role="alert">
    <p>{view.error}</p>
    <button onclick={() => view.load()}>{t.common.retry}</button>
  </div>
{:else if slow}
  <p class="pending" role="status">{t.common.loading}</p>
{/if}

<style>
  .pending {
    margin: 0;
    padding: 24px;
    color: var(--text-muted);
  }

  .pending p {
    margin: 0 0 12px;
    overflow-wrap: anywhere;
  }

  .pending button {
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    color: var(--text);
  }

  .pending button:hover {
    background: var(--bg-hover);
  }
</style>
