<script lang="ts">
  // Risograph backdrop (gitea#69): grainy paper and halftone geometric shapes on the edges,
  // printed in two inks that overlap (multiply; `screen` on black paper, #513) with a slight offset.
  // Nothing is animated: a print does not move.
  let { intense = false }: { intense?: boolean } = $props();
</script>

<div class="scene" class:intense aria-hidden="true">
  <svg viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice">
    <defs>
      <pattern
        id="riso-dots-a"
        width="9"
        height="9"
        patternUnits="userSpaceOnUse"
        patternTransform="rotate(15)"
      >
        <circle cx="4.5" cy="4.5" r="2.6" style="fill: var(--ink-a)" />
      </pattern>
      <pattern
        id="riso-dots-b"
        width="8"
        height="8"
        patternUnits="userSpaceOnUse"
        patternTransform="rotate(-30)"
      >
        <circle cx="4" cy="4" r="2.2" style="fill: var(--ink-b)" />
      </pattern>
      <filter id="riso-grain">
        <feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="3" stitchTiles="stitch" />
        <feColorMatrix values="0 0 0 0 0.11  0 0 0 0 0.1  0 0 0 0 0.17  0 0 0 0.55 0" />
      </filter>
    </defs>

    <!-- Pink ink: large circle at the top left, triangle at the bottom right. -->
    <g class="ink">
      <circle cx="120" cy="140" r="210" fill="url(#riso-dots-a)" />
      <path d="M1600 1000 L1600 560 L1240 1000 Z" fill="url(#riso-dots-a)" />
      <rect x="1440" y="90" width="120" height="120" style="fill: var(--ink-a)" opacity="0.85" />
    </g>

    <!-- Blue ink, offset by a few pixels: half disc, bands, small solid circle. -->
    <g class="ink">
      <path d="M0 1000 L0 700 A 300 300 0 0 1 300 1000 Z" fill="url(#riso-dots-b)" />
      <circle cx="132" cy="150" r="120" style="fill: var(--ink-b)" opacity="0.8" />
      <g style="fill: var(--ink-b)" opacity="0.75">
        <rect x="1380" y="250" width="200" height="14" transform="rotate(-8 1480 257)" />
        <rect x="1380" y="280" width="160" height="14" transform="rotate(-8 1460 287)" />
        <rect x="1380" y="310" width="120" height="14" transform="rotate(-8 1440 317)" />
      </g>
      <circle cx="1452" cy="104" r="40" style="fill: var(--ink-b)" opacity="0.9" />
    </g>

    <g class="grain">
      <rect width="1600" height="1000" filter="url(#riso-grain)" />
    </g>
  </svg>
</div>

<style>
  .scene {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    --ink-a: color-mix(in srgb, var(--accent) 80%, #ff6fb5);
    --ink-b: var(--riso-blue);
  }

  svg {
    width: 100%;
    height: 100%;
  }

  /* Two inks overlapping as on the drum. */
  .ink {
    mix-blend-mode: var(--riso-blend);
    opacity: 0.55;
  }

  .intense .ink {
    opacity: 0.4;
  }

  .grain {
    opacity: 0.18;
  }

  /* Black paper: pale grain, and inks that stay darker than the text laid on them. */
  :global(:root[data-scheme="dark"]) .grain {
    filter: invert(1);
    opacity: 0.07;
  }

  :global(:root[data-scheme="dark"]) .ink {
    opacity: 0.32;
  }

  :global(:root[data-scheme="dark"]) .intense .ink {
    opacity: 0.22;
  }
</style>
