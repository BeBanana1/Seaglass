<!-- Row of the sidebar: an entry (Home, Library…), a row of the library tree (#469) or a pin. The
     themes style the page shown through `.nav-row.active`, the same for all. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import {
    menu as opened,
    menuPosition,
    openMenu,
    type MenuEntry,
  } from "../lib/stores/menu.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    label,
    active,
    current = active,
    icon,
    entry = false,
    level = 0,
    onclick,
    badge,
    actions,
    menu,
    dropTarget = false,
    ...rest
  }: {
    label: string;
    /** Page shown. */
    active: boolean;
    /** Gets `aria-current`: a page can be on several rows, only one says it. */
    current?: boolean;
    icon?: IconName;
    /** One of the main entries, larger than what is listed under them. */
    entry?: boolean;
    /** Depth in the library tree. */
    level?: number;
    /** None: a place to drop something, with nothing to open. */
    onclick?: () => void;
    /** After the label, in the same button. */
    badge?: Snippet;
    /** Buttons at the end of the row (`.nav-action`). */
    actions?: Snippet;
    /** Entries of its context menu: right click, Menu key or Shift+F10. */
    menu?: () => MenuEntry[];
    /** What is dragged goes there if it is dropped (#469). */
    dropTarget?: boolean;
  } & HTMLAttributes<HTMLDivElement> = $props();

  let row = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();
  const menuOpen = $derived(!!row && opened.open?.owner === row);

  export function focus() {
    button?.focus();
  }

  function onContextmenu(e: MouseEvent) {
    if (!menu || !button) return;
    e.preventDefault();
    openMenu({ ...menuPosition(e, button), entries: menu(), from: button, owner: row });
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  {...rest}
  class="nav-row"
  class:active
  class:entry
  class:branch={level > 0}
  class:menu-open={menuOpen}
  class:drop-target={dropTarget}
  style:--level={level || undefined}
  bind:this={row}
  oncontextmenu={onContextmenu}
>
  {#if onclick}
    <button
      class="nav-open"
      bind:this={button}
      aria-current={current ? "page" : undefined}
      {onclick}
      title={entry ? undefined : label}
    >
      {#if icon}<Icon name={icon} size={entry ? 18 : 14} filled={active} />{/if}
      <span class="nav-label">{label}</span>
      {@render badge?.()}
    </button>
  {:else}
    <span class="nav-open"><span class="nav-label">{label}</span></span>
  {/if}
  {@render actions?.()}
</div>

<style>
  .nav-row {
    flex: none;
    display: flex;
    align-items: center;
    border-radius: var(--radius);
    color: var(--text-muted);
  }

  .nav-row:hover,
  .nav-row.menu-open,
  .nav-row.drop-target {
    color: var(--text);
    background: var(--bg-hover);
  }

  .nav-row.active {
    color: var(--text);
    background: var(--bg-raised);
  }

  .nav-row.drop-target {
    outline: 2px solid var(--accent-text);
    outline-offset: -2px;
  }

  /* On the accent background some themes give it: inside it, or the ring would merge with what is
     around the row. */
  .nav-row.active.drop-target {
    outline-color: currentColor;
    outline-offset: -4px;
  }

  /* The row's color, which themes with an accent background set (#113). */
  .nav-row > :global(button) {
    color: inherit;
  }

  .nav-open {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 8px 12px 8px calc(12px + var(--level, 0) * 12px);
    border-radius: inherit;
    text-align: left;
    font-size: 13px;
    font-weight: 500;
  }

  .entry .nav-open {
    gap: 10px;
    font-size: inherit;
  }

  /* Tighter than the pins: a tree is long, and its names have less room. */
  .branch .nav-open {
    padding-block: 6px;
    padding-right: 6px;
  }

  .nav-label {
    flex: 1;
    min-width: 0;
  }

  .nav-row:not(.entry) .nav-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .nav-row > :global(.nav-action) {
    flex: none;
    display: flex;
    padding: 6px;
    margin-right: 4px;
    border-radius: min(var(--radius), 6px);
  }

  .nav-row > :global(.nav-action:hover) {
    background: color-mix(in srgb, currentColor 14%, transparent);
  }

  /* The lists scroll: a ring around the row would be cut on both sides. */
  .nav-row:not(.entry) > :global(button:focus-visible) {
    outline-offset: -2px;
  }
</style>
