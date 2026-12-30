<script lang="ts">
  // Enlarged cover (#494): a click zooms in where the pointer is, another one zooms out. The mouse
  // moves the zoomed image by moving, a finger by dragging it, the keyboard with the arrows.
  import { commands, type CoverSizes } from "../lib/ipc";
  import { arrow, CENTER, drag, pointAt, ZOOM, type Point } from "../lib/coverZoom";
  import { t } from "../lib/i18n.svelte";
  import { modal } from "../lib/modal";
  import { closeCover, type EnlargedCover } from "../lib/stores/coverView.svelte";
  import Icon from "./Icon.svelte";

  let { cover }: { cover: EnlargedCover } = $props();

  let sizes = $state<CoverSizes | null>(null);
  /** The original can weigh more than 10 MB: only once zoomed, or if TIDAL has no large one. */
  let original = $state(false);
  let zoomed = $state(false);
  let origin = $state<Point>(CENTER);
  let frame = $state<HTMLButtonElement>();
  /** Last place of the finger that drags the image. */
  let finger: Point | null = null;

  $effect(() => {
    let left = false;
    commands
      .coverSizes(cover.url)
      .then((s) => !left && (sizes = s))
      // The image already there stays.
      .catch((e) => console.warn("cover sizes:", e));
    return () => (left = true);
  });

  $effect(() => frame?.focus({ preventScroll: true }));

  function toggle(e: MouseEvent) {
    zoomed = !zoomed;
    if (!zoomed) return;
    original = true;
    // `detail` is 0 for a click made with the keyboard: it has no place.
    origin =
      e.detail && frame ? pointAt(frame.getBoundingClientRect(), e.clientX, e.clientY) : CENTER;
  }

  function onpointerdown(e: PointerEvent) {
    finger = e.pointerType === "mouse" ? null : { x: e.clientX, y: e.clientY };
  }

  function onpointermove(e: PointerEvent) {
    if (!zoomed || !frame) return;
    const rect = frame.getBoundingClientRect();
    if (e.pointerType === "mouse") {
      origin = pointAt(rect, e.clientX, e.clientY);
    } else if (finger) {
      origin = drag(origin, e.clientX - finger.x, e.clientY - finger.y, rect.width);
      finger = { x: e.clientX, y: e.clientY };
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (!zoomed || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const next = arrow(origin, e.key);
    if (!next) return;
    e.preventDefault();
    origin = next;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div
  class="cover-view"
  role="dialog"
  aria-modal="true"
  aria-label={t.views.cover.title(cover.title)}
  tabindex="-1"
  use:modal={closeCover}
  onclick={(e) => e.target === e.currentTarget && closeCover()}
>
  <button
    class="cover-frame"
    class:zoomed
    bind:this={frame}
    onclick={toggle}
    {onpointerdown}
    {onpointermove}
    onpointerup={() => (finger = null)}
    onpointercancel={() => (finger = null)}
    {onkeydown}
    aria-label={zoomed ? t.views.cover.zoomOut : t.views.cover.zoomIn}
  >
    <!-- One over the other: a larger image covers the one below as it arrives, and one that fails
         shows nothing. -->
    <span
      class="cover-images"
      style:transform={zoomed ? `scale(${ZOOM})` : null}
      style:transform-origin={`${origin.x * 100}% ${origin.y * 100}%`}
    >
      <img src={cover.url} alt="" draggable="false" />
      {#if sizes}
        <img src={sizes.largeUrl} alt="" draggable="false" onerror={() => (original = true)} />
        {#if original}<img src={sizes.originalUrl} alt="" draggable="false" />{/if}
      {/if}
    </span>
  </button>
  <button
    class="cover-close"
    onclick={closeCover}
    title={t.common.close}
    aria-label={t.common.close}
  >
    <Icon name="close" />
  </button>
</div>

<style>
  .cover-view {
    --margin: 32px;
    position: fixed;
    inset: 0;
    z-index: 90;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.85);
    animation: cover-view-in 140ms ease-out;
  }

  @keyframes cover-view-in {
    from {
      opacity: 0;
    }
  }

  .cover-frame {
    --side: min(100vw - 2 * var(--margin), 100dvh - 2 * var(--margin));
    width: var(--side);
    height: var(--side);
    padding: 0;
    overflow: hidden;
    border-radius: 4px;
    cursor: zoom-in;
    /* A finger moves the image, not the page. */
    touch-action: none;
  }

  .cover-frame.zoomed {
    cursor: zoom-out;
  }

  .cover-images {
    display: grid;
    width: 100%;
    height: 100%;
    transition: transform 180ms ease-out;
  }

  .cover-images img {
    grid-area: 1 / 1;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    object-fit: cover;
  }

  /* On the dark veil or on the image, in every theme. */
  .cover-close {
    position: absolute;
    top: calc(var(--safe-top) + 12px);
    right: 12px;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border-radius: 50%;
    color: #fff;
    background: rgb(0 0 0 / 0.6);
  }

  .cover-close:hover {
    background: rgb(70 70 70 / 0.9);
  }

  :global(:root[data-platform="android"]) .cover-view {
    --margin: 12px;
  }

  :global(:root[data-platform="android"]) .cover-close {
    width: 44px;
    height: 44px;
  }
</style>
