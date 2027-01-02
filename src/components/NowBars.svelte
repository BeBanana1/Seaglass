<script lang="ts">
  // Equalizer bars of the current track (gitea#241), mounted only on the active row.
  import { pageShown, player } from "../lib/stores/player.svelte";
</script>

<span class="now-bars" class:paused={!player.playing || !pageShown()} aria-hidden="true">
  <i></i><i></i><i></i>
</span>

<style>
  .now-bars {
    display: inline-flex;
    align-items: flex-end;
    justify-content: center;
    gap: 2px;
    width: 14px;
    height: 12px;
    color: var(--accent-text);
  }

  .now-bars i {
    width: 3px;
    height: 100%;
    border-radius: 1px;
    background: currentColor;
    transform-origin: bottom;
    animation: now-bars 0.9s steps(9) infinite alternate;
  }

  .now-bars i:nth-child(2) {
    animation-delay: -0.3s;
  }

  .now-bars i:nth-child(3) {
    animation-delay: -0.6s;
  }

  .now-bars.paused i {
    animation-play-state: paused;
  }

  @keyframes now-bars {
    from {
      transform: scaleY(0.25);
    }
    to {
      transform: scaleY(1);
    }
  }

  /* Desert theme (gitea#399): at the start of an album, the bars beat without a regular rhythm. */
  :global(:root[data-egg-walk]) .now-bars i {
    animation-timing-function: steps(3, jump-none);
    animation-duration: 0.53s;
  }

  :global(:root[data-egg-walk]) .now-bars i:nth-child(2) {
    animation-duration: 1.27s;
  }

  :global(:root[data-egg-walk]) .now-bars i:nth-child(3) {
    animation-duration: 0.81s;
  }

  /* Search "silence" (gitea#399): the bars freeze for a moment. */
  :global(:root[data-egg="silence"]) .now-bars i {
    animation-play-state: paused;
  }

  :global(:root[data-motion="reduced"]) .now-bars i {
    transform: scaleY(0.7);
  }

  /* Android (#277): no looping decoration outside the background (`docs/android.md`). The bars
     stay, still, at three heights; this row is also mounted under "Now playing". */
  :global(:root[data-platform="android"]) .now-bars i {
    animation: none;
    transform: scaleY(0.55);
  }

  :global(:root[data-platform="android"]) .now-bars i:nth-child(2) {
    transform: scaleY(1);
  }

  :global(:root[data-platform="android"]) .now-bars i:nth-child(3) {
    transform: scaleY(0.75);
  }
</style>
