<script lang="ts">
  // Single context menu (gitea#52), opened by `openMenu` (lib/stores/menu.svelte.ts).
  // Closes on a click elsewhere, Escape, Tab, the wheel, a resize or a page change.
  import { untrack } from "svelte";
  import { closeMenu, menu, menuWindowResized, type MenuItem } from "../lib/stores/menu.svelte";
  import { nav } from "../lib/stores/nav.svelte";
  import Icon from "./Icon.svelte";

  const MARGIN = 8;

  let el = $state<HTMLElement>();
  let pos = $state({ x: 0, y: 0 });

  // Repositioned within the window once the size is known, then focus on the first entry.
  $effect(() => {
    const open = menu.open;
    if (!open || !el) return;
    const { width, height } = el.getBoundingClientRect();
    // Room kept at the top and bottom: the margin, plus on Android the status and navigation
    // bars and the keyboard (#277). The style resolves them into its scroll margins.
    const style = getComputedStyle(el);
    const top = parseFloat(style.scrollMarginTop) || MARGIN;
    const bottom = parseFloat(style.scrollMarginBottom) || MARGIN;
    const x = Math.max(MARGIN, Math.min(open.x, innerWidth - width - MARGIN));
    const below = open.y + height <= innerHeight - bottom;
    const wanted = below ? open.y : (open.aboveY ?? open.y) - height;
    const y = Math.max(top, Math.min(wanted, innerHeight - bottom - height));
    pos = { x, y };
    el.querySelector<HTMLElement>("[role^=menuitem]")?.focus({ preventScroll: true });
  });

  $effect(() => {
    void nav.stack;
    untrack(closeMenu);
  });

  function close(restoreFocus: boolean) {
    const from = menu.open?.from;
    closeMenu();
    if (restoreFocus) from?.focus({ preventScroll: true });
  }

  // The focus goes back first (#413): a dialog that the action opens gives it back in turn, and a
  // list that the action shortens knows where it was.
  function run(item: MenuItem) {
    close(true);
    item.action();
  }

  function items(): HTMLElement[] {
    return Array.from(el?.querySelectorAll<HTMLElement>("[role^=menuitem]") ?? []);
  }

  function onKeydown(e: KeyboardEvent) {
    const all = items();
    const i = all.indexOf(document.activeElement as HTMLElement);
    let next: number | null = null;
    if (e.key === "ArrowDown") next = (i + 1) % all.length;
    else if (e.key === "ArrowUp") next = (i - 1 + all.length) % all.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = all.length - 1;
    else if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      e.stopPropagation();
      close(true);
      return;
    }
    if (next !== null) {
      e.preventDefault();
      e.stopPropagation();
      all[next]?.focus();
    }
  }

  // The element that opened the menu handles a second click itself ("…" button = toggle).
  function outside(target: EventTarget | null): boolean {
    const node = target as Node | null;
    return !el?.contains(node) && !menu.open?.from?.contains(node);
  }

  function onPointerdown(e: PointerEvent) {
    if (menu.open && outside(e.target)) closeMenu();
  }

  function onWheel(e: WheelEvent) {
    if (menu.open && !el?.contains(e.target as Node)) closeMenu();
  }

  function dismiss() {
    if (menu.open) closeMenu();
  }
</script>

<svelte:window
  onpointerdowncapture={onPointerdown}
  onwheel={onWheel}
  onresize={menuWindowResized}
  onblur={dismiss}
/>

{#if menu.open}
  <div
    class="context-menu"
    role="menu"
    tabindex="-1"
    bind:this={el}
    style:left="{pos.x}px"
    style:top="{pos.y}px"
    onkeydown={onKeydown}
    oncontextmenu={(e) => e.preventDefault()}
  >
    <!-- Without a key: a menu reopened over another must replace its entries. -->
    {#each menu.open.entries as entry}
      {#if entry === "separator"}
        <div class="context-menu-sep" role="separator"></div>
      {:else}
        <button
          class="context-menu-item"
          role={entry.checked === undefined ? "menuitem" : "menuitemradio"}
          aria-checked={entry.checked}
          tabindex="-1"
          onclick={() => run(entry)}
        >
          {#if entry.checked}<Icon name="check" size={16} />{:else if entry.icon}<Icon
              name={entry.icon}
              size={16}
              filled={entry.filled}
            />{:else}<span class="no-icon"></span>{/if}
          <span>{entry.label}</span>
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .context-menu {
    position: fixed;
    z-index: 100;
    display: flex;
    flex-direction: column;
    min-width: 210px;
    max-width: 320px;
    padding: 4px;
    border: var(--dialog-border);
    border-radius: var(--popover-radius);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--popover-shadow);
    font-size: 13px;
    /* Not for scrolling: the script reads them as the room to keep around the menu (#277). */
    scroll-margin-top: calc(var(--safe-top, 0px) + 8px);
    scroll-margin-bottom: calc(max(var(--safe-bottom, 0px), var(--keyboard-inset, 0px)) + 8px);
    /* A long menu scrolls instead of leaving the screen. */
    max-height: calc(
      100dvh - var(--safe-top, 0px) - max(var(--safe-bottom, 0px), var(--keyboard-inset, 0px)) -
        16px
    );
    overflow-y: auto;
  }

  .context-menu:focus {
    outline: none;
  }

  .context-menu-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: max(0px, calc(var(--radius) - 4px));
    color: var(--text);
    text-align: left;
  }

  .context-menu-item span:last-child {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .context-menu-item :global(svg) {
    color: var(--text-muted);
  }

  .context-menu-item:hover,
  .context-menu-item:focus-visible,
  .context-menu-item:focus {
    outline: none;
    background: var(--bg-hover);
  }

  .context-menu-item:hover :global(svg),
  .context-menu-item:focus :global(svg) {
    color: var(--accent-text);
  }

  .no-icon {
    width: 16px;
  }

  .context-menu-sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--border);
  }

  /* Android (#277): items a finger can hit, 44 px high. */
  :global(:root[data-platform="android"]) .context-menu-item {
    min-height: 44px;
  }
</style>
