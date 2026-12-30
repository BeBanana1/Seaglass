<script lang="ts">
  // Makes a cover clickable, to enlarge it (#494). It fills the element around it, which keeps its
  // class: the themes dress that one.
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { openCover } from "../lib/stores/coverView.svelte";

  let { url, title, children }: { url: string; title: string; children: Snippet } = $props();
</script>

<button
  class="cover-button"
  onclick={() => openCover({ url, title })}
  title={t.views.cover.enlarge}
  aria-label={t.views.cover.enlarge}
>
  {@render children()}
</button>

<style>
  .cover-button {
    display: grid;
    width: 100%;
    height: 100%;
    padding: 0;
    border-radius: inherit;
    cursor: zoom-in;
  }

  /* Inside: the element around may cut what is outside of it. */
  .cover-button:focus-visible {
    outline-offset: -4px;
  }
</style>
