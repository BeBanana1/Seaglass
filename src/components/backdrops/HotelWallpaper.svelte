<script lang="ts">
  // Grand hotel backdrop (gitea#339): pink striped wallpaper, burgundy wainscoting at the bottom,
  // mustard frieze, pale blue medallion top center, all symmetrical. Nothing is animated.
  let { intense = false }: { intense?: boolean } = $props();
</script>

<div class="scene" class:intense aria-hidden="true">
  <div class="stripes"></div>
  <div class="wainscot"></div>
  <svg class="crest" viewBox="0 0 200 120">
    <ellipse cx="100" cy="60" rx="90" ry="54" fill="var(--gh-blue)" opacity="0.55" />
    <ellipse
      cx="100"
      cy="60"
      rx="80"
      ry="45"
      fill="none"
      stroke="var(--gh-ink)"
      stroke-width="1.5"
      opacity="0.5"
    />
    <ellipse
      cx="100"
      cy="60"
      rx="74"
      ry="40"
      fill="none"
      stroke="var(--gh-mustard)"
      stroke-width="3"
      opacity="0.7"
    />
    <path d="M100 32 L108 56 L100 88 L92 56 Z" fill="var(--gh-ink)" opacity="0.4" />
  </svg>
</div>

<style>
  .scene {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    background: var(--bg);
  }

  /* Wallpaper stripes: two pinks and a hairline, repeated identically. */
  .stripes {
    position: absolute;
    inset: 0;
    background: linear-gradient(
        90deg,
        transparent 34px,
        var(--gh-stripe) 34px 58px,
        color-mix(in srgb, var(--gh-ink) 10%, transparent) 58px 59px,
        transparent 59px
      )
      0 0 / 60px 100%;
  }

  /* Wainscoting: burgundy band, mustard frieze above it. */
  .wainscot {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 12%;
    background:
      linear-gradient(var(--gh-mustard), var(--gh-mustard)) top / 100% 6px no-repeat,
      linear-gradient(var(--gh-molding), var(--gh-molding)) 0 10px / 100% 2px no-repeat,
      linear-gradient(90deg, var(--gh-wood-light) 70px, var(--gh-wood) 0) 0 0 / 72px 100%;
    opacity: 0.85;
  }

  .crest {
    position: absolute;
    top: 2%;
    left: 50%;
    width: 220px;
    transform: translateX(-50%);
  }

  /* Pale: the rules of the medallion pass under the header, whose text has the color of the ink
     (1.7:1 on them at full strength, #513). */
  .crest {
    opacity: 0.25;
  }

  /* "Now playing": paler wallpaper, without the medallion (it fell under the buttons) nor the
     wainscoting, on which the next tracks could not be read (1.0:1, #513). */
  .intense .stripes {
    opacity: 0.6;
  }

  .intense :is(.crest, .wainscot) {
    display: none;
  }
</style>
