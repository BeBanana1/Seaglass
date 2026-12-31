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

  /** From there, a press moves the image and is no longer a click (px). */
  const CLICK_SLOP = 8;

  let sizes = $state<CoverSizes | null>(null);
  /** The original can weigh more than 10 MB: only once zoomed, or if TIDAL has no large one. */
  let original = $state(false);
  // Taken away: WebKit draws a frame for an image that failed.
  let largeFailed = $state(false);
  let originalFailed = $state(false);
  let zoomed = $state(false);
  let origin = $state<Point>(CENTER);
  let frame = $state<HTMLButtonElement>();
  /** Press in progress on the zoomed image, followed even outside the frame. */
  let press: { id: number; start: Point; last: Point; moved: boolean } | null = null;
  /** The last press moved the image: the click that may follow is not one. Until the next press or
   *  key, not for a moment only: after a touch, the click comes in a later task. */
  let dragged = false;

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
    // A second finger changes nothing.
    if (!zoomed || !e.isPrimary || e.button !== 0) return;
    const at = { x: e.clientX, y: e.clientY };
    press = { id: e.pointerId, start: at, last: at, moved: false };
    try {
      frame?.setPointerCapture(e.pointerId);
    } catch {
      /* the pointer is already gone: the press is followed as long as it stays on the frame */
    }
  }

  function onpointermove(e: PointerEvent) {
    if (!zoomed || !frame) return;
    const held = press?.id === e.pointerId ? press : null;
    const rect = frame.getBoundingClientRect();
    if (e.pointerType === "mouse") origin = pointAt(rect, e.clientX, e.clientY);
    if (!held) return;
    if (e.pointerType !== "mouse") {
      origin = drag(origin, e.clientX - held.last.x, e.clientY - held.last.y, rect.width);
    }
    held.last = { x: e.clientX, y: e.clientY };
    held.moved ||= Math.hypot(e.clientX - held.start.x, e.clientY - held.start.y) > CLICK_SLOP;
  }

  function endPress(e: PointerEvent) {
    if (press?.id !== e.pointerId) return;
    dragged = press.moved;
    press = null;
  }

  /** Before the frame, which would zoom out, and the veil, which would close. */
  function onclickcapture(e: MouseEvent) {
    if (!dragged) return;
    dragged = false;
    e.stopPropagation();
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
  onpointerdowncapture={() => (dragged = false)}
  onkeydowncapture={() => (dragged = false)}
  {onclickcapture}
  onclick={(e) => e.target === e.currentTarget && closeCover()}
>
  <button
    class="cover-frame"
    class:zoomed
    bind:this={frame}
    onclick={toggle}
    {onpointerdown}
    {onpointermove}
    onpointerup={endPress}
    onpointercancel={endPress}
    onlostpointercapture={endPress}
    {onkeydown}
    aria-label={zoomed ? t.views.cover.zoomOut : t.views.cover.zoomIn}
  >
    <!-- One over the other: a larger image covers the one below as it arrives. -->
    <span
      class="cover-images"
      style:transform={zoomed ? `scale(${ZOOM})` : null}
      style:transform-origin={`${origin.x * 100}% ${origin.y * 100}%`}
    >
      <img src={cover.url} alt="" draggable="false" />
      {#if sizes && !largeFailed}
        <img
          src={sizes.largeUrl}
          alt=""
          draggable="false"
          onerror={() => (largeFailed = original = true)}
        />
      {/if}
      {#if sizes && original && !originalFailed}
        <img
          src={sizes.originalUrl}
          alt=""
          draggable="false"
          onerror={() => (originalFailed = true)}
        />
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
