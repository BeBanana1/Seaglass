<!-- Chevron that opens and closes a branch of the library tree (#469), at the end of its row. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let {
    name,
    open,
    controls,
    onclick,
  }: {
    /** What the branch is under. */
    name: string;
    open: boolean;
    /** Id of the list it opens. */
    controls: string;
    onclick: () => void;
  } = $props();
</script>

<button
  class="nav-action branch-toggle"
  class:open
  aria-expanded={open}
  aria-controls={open ? controls : undefined}
  aria-label={t.library.tree.contents(name)}
  {onclick}
>
  <Icon name="chevronRight" size={14} />
</button>

<style>
  .branch-toggle > :global(svg) {
    transition: transform var(--motion-fast);
  }

  .open > :global(svg) {
    transform: rotate(90deg);
  }
</style>
