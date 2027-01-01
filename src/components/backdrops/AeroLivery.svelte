<script lang="ts">
  // Aero backdrop (gitea#101): aircraft livery sheet. Vertical yellow band on the right,
  // yellow / slate diagonal band at the bottom left (not in "Now playing"), dot grid,
  // graduated ruler at the bottom.
  // Only the bottom ruler scrolls, slowly, during playback (`data-playing` on <html>).
  let { intense = false }: { intense?: boolean } = $props();
</script>

<div class="scene" class:intense aria-hidden="true">
  <!-- Yellow band on the right, slate hairline on its left. A drawing of its own, cut under the header
       at night: the cut is in pixels of the window, the drawing is cropped by its proportions. -->
  <svg class="band" viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice">
    <rect class="stripe" x="1490" y="0" width="110" height="1000" />
    <rect x="1486" y="0" width="4" height="1000" fill="var(--aero-ink)" />
  </svg>

  <svg viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice">
    <defs>
      <pattern id="aero-dots" width="16" height="16" patternUnits="userSpaceOnUse">
        <circle cx="8" cy="8" r="1.4" fill="var(--aero-ink)" opacity="0.28" />
      </pattern>
      <pattern id="aero-ticks" width="40" height="24" patternUnits="userSpaceOnUse">
        <rect x="0" y="0" width="2" height="24" fill="var(--aero-ink)" />
        <rect x="20" y="12" width="2" height="12" fill="var(--aero-ink)" />
      </pattern>
    </defs>

    <!-- Dot grid (middle left) and darker blue block (bottom right). -->
    <rect x="40" y="180" width="300" height="360" fill="url(#aero-dots)" />
    <rect x="1180" y="700" width="306" height="300" fill="var(--aero-block)" />

    <!-- Diagonal livery band: slate then yellow, from the bottom left corner. -->
    <g class="livery" transform="rotate(-38 0 1000)">
      <rect x="-200" y="900" width="900" height="54" fill="var(--aero-ink)" />
      <rect x="-200" y="954" width="900" height="70" fill="var(--aero-yellow)" />
      <rect x="-200" y="1024" width="900" height="6" fill="var(--aero-ink)" />
    </g>

    <!-- Marks: dashes, dots, small framed square. -->
    <g fill="var(--aero-ink)">
      <rect x="40" y="60" width="28" height="3" />
      <rect x="40" y="600" width="28" height="3" />
      <circle cx="1440" cy="60" r="3" />
      <circle cx="1440" cy="600" r="3" />
      <circle
        cx="54"
        cy="640"
        r="5"
        fill="var(--aero-yellow)"
        stroke="var(--aero-ink)"
        stroke-width="2"
      />
      <circle cx="54" cy="656" r="5" />
      <circle cx="54" cy="672" r="5" />
    </g>
    <rect
      x="1380"
      y="120"
      width="72"
      height="56"
      fill="none"
      stroke="var(--aero-ink)"
      stroke-width="3"
    />
    <path d="M1396 160 L1416 132 L1436 160 Z" fill="var(--aero-ink)" />

    <!-- Graduated ruler at the bottom (scrolls during playback). -->
    <g class="ruler-wrap">
      <rect class="ruler" x="-40" y="976" width="1680" height="24" fill="url(#aero-ticks)" />
    </g>
  </svg>
</div>

<style>
  .scene {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }

  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .intense {
    opacity: 0.6;
  }

  .stripe {
    fill: var(--aero-yellow);
  }

  /* Pale text and icons at night, unreadable on yellow: the band starts under the header, level with
     the panels, and takes the blue of the blocks in "Now playing". */
  :global(:root[data-scheme="dark"]) .scene:not(.intense) .band {
    clip-path: inset(calc(var(--safe-top, 0px) + 59px) 0 0);
  }

  :global(:root[data-scheme="dark"]) .intense .stripe {
    fill: var(--aero-block);
  }

  :global(:root[data-scheme="dark"]) .intense {
    opacity: 0.4;
  }

  /* In "Now playing", the band would pass under the title and its labels. */
  .intense .livery {
    display: none;
  }

  .ruler {
    opacity: 0.45;
  }

  :global(:root[data-playing="true"]) .ruler {
    animation: slide 6s steps(60) infinite;
  }

  @keyframes slide {
    to {
      transform: translateX(40px);
    }
  }
</style>
