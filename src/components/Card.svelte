<script lang="ts">
  import type { MediaItem } from "../lib/ipc";
  import { mediaImage, mediaSubtitle, mediaTitle } from "../lib/format";
  import { cardMenu, cardPin, cardRoute } from "../lib/cardMenu";
  import { pinDrag } from "../lib/pinDrag.svelte";
  import { platform } from "../lib/platform.svelte";
  import { menu, menuPosition, openMenu } from "../lib/stores/menu.svelte";
  import { go } from "../lib/stores/nav.svelte";
  import { t } from "../lib/i18n.svelte";

  let {
    item,
    note,
  }: {
    item: MediaItem;
    /** Extra line under the card (play count, duration). */
    note?: string;
  } = $props();

  let cardEl = $state<HTMLButtonElement>();
  const menuOpen = $derived(!!cardEl && menu.open?.owner === cardEl);

  // Right click, Menu key or Shift+F10 (gitea#81): open, favorite, links.
  function onContextmenu(e: MouseEvent) {
    e.preventDefault();
    const card = e.currentTarget as HTMLButtonElement;
    openMenu({ ...menuPosition(e, card), entries: cardMenu(item), from: card, owner: card });
  }

  const image = $derived(mediaImage(item));

  // Dragged onto the pins of the sidebar (#505). Android has neither the sidebar nor HTML5 drag.
  const pin = $derived(platform.mobile ? null : cardPin(item));
</script>

<button
  class="card"
  class:menu-open={menuOpen}
  bind:this={cardEl}
  onclick={() => go(cardRoute(item))}
  oncontextmenu={onContextmenu}
  draggable={pin ? "true" : undefined}
  ondragstart={(e) => pin && pinDrag.dragstart(e, pin)}
  ondragend={() => pinDrag.end()}
>
  <div class="image" class:round={item.kind === "artist"}>
    {#if image}
      <!-- Otherwise the browser drags the image, not the card. -->
      <img
        decoding="async"
        src={image}
        alt=""
        loading="lazy"
        draggable={platform.mobile ? undefined : "false"}
      />
    {/if}
  </div>
  <span class="title">
    {mediaTitle(item)}
    {#if item.kind === "album" && item.explicit}<span class="badge muted">E</span>{/if}
    {#if item.kind === "album" && item.ai}<span class="badge muted">{t.common.ai}</span>{/if}
    {#if item.kind === "album" && item.hires}<span class="badge">HI-RES</span>{/if}
  </span>
  <span class="sub">{mediaSubtitle(item)}</span>
  {#if note}<span class="sub">{note}</span>{/if}
</button>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    padding: 10px;
    border-radius: var(--radius);
    text-align: left;
  }

  .card:hover,
  .card.menu-open {
    background: var(--bg-hover);
  }

  .image {
    aspect-ratio: 1;
    margin-bottom: 6px;
    border-radius: var(--radius-card);
    overflow: hidden;
    background: var(--bg-raised);
    box-shadow: var(--shadow-cover, none);
  }

  .image.round {
    border-radius: 50%;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .title,
  .sub {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }

  .title {
    font-weight: 500;
  }

  .sub {
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
