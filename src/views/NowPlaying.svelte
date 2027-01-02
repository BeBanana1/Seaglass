<script lang="ts">
  // Immersive "Now playing" view: large cover, signal path, up next,
  // and a collapsible side panel: queue (gitea#20) or lyrics (gitea#5).
  import { untrack } from "svelte";
  import { player } from "../lib/stores/player.svelte";
  import { queue } from "../lib/stores/queue.svelte";
  import {
    remoteControl,
    selectComputer,
    selectPhone,
    sendRemote,
  } from "../lib/stores/remoteControl.svelte";
  import { pushToComputer } from "../lib/stores/handoff.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { commands, type Track, type TrackId } from "../lib/ipc";
  import { followLyrics, lyricsGiveWay, lyricsTrack } from "../lib/stores/lyrics.svelte";
  import { nowPlayingBackground, setNowPlayingPanel, ui } from "../lib/stores/ui.svelte";
  import { nav } from "../lib/stores/nav.svelte";
  import Backdrop from "../components/backdrops/Backdrop.svelte";
  import Icon from "../components/Icon.svelte";
  import { platform } from "../lib/platform.svelte";
  import { appWindow, toggleFullscreen } from "../lib/stores/window.svelte";
  import { t } from "../lib/i18n.svelte";
  import { modal } from "../lib/modal";
  import { swipe } from "../lib/swipe";
  import NowPlayingPanels from "./nowPlaying/NowPlayingPanels.svelte";
  import NowPlayingSheet from "./nowPlaying/NowPlayingSheet.svelte";
  import NowPlayingTrack from "./nowPlaying/NowPlayingTrack.svelte";

  let {
    onClose,
    onNavigate,
  }: {
    onClose: () => void;
    /** A page was opened from here: the view only leaves its place to it. */
    onNavigate: () => void;
  } = $props();

  const isRemote = $derived(remoteControl.isComputer);
  const current = $derived(isRemote ? remoteControl.currentTrack : player.currentTrack);
  const manualList = $derived(isRemote ? remoteControl.manualTracks : queue.view.manual);
  const upcomingList = $derived(isRemote ? remoteControl.upcomingTracks : queue.view.upcoming);
  const upNext = $derived([...manualList, ...upcomingList].slice(0, 5));
  /** Index in `upNext` of the suggestion mixed into the list (#379), -1 without one. */
  const suggestedAt = $derived(!isRemote && queue.view.suggestedNext ? manualList.length : -1);

  /** Plays track `i` of `upNext` (gitea#167): manual queue first, then the rest of the context. */
  async function playUpNext(i: number, track: Track) {
    const manual = manualList.length;
    if (isRemote) {
      if (i < manual)
        await sendRemote({ kind: "jump", part: "manual", index: i, trackId: track.id });
      else
        await sendRemote({ kind: "jump", part: "upcoming", index: i - manual, trackId: track.id });
      return;
    }
    try {
      if (i < manual) await commands.playFromQueue("manual", i, track.id);
      else await commands.playFromQueue("upcoming", i - manual, track.id);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
  const panel = $derived(ui.nowPlayingPanel);
  const background = $derived(nowPlayingBackground());

  // Wide window (gitea#119): lyrics and queue side by side, independent buttons. Elsewhere, one
  // panel at a time; "both" (window made narrower) keeps the lyrics, with the "Up next" strip.
  const WIDE = "(min-width: 1400px)";
  let wide = $state(!platform.mobile && matchMedia(WIDE).matches);
  $effect(() => {
    if (platform.mobile) return;
    const query = matchMedia(WIDE);
    const onChange = () => (wide = query.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  });

  const lyricsChosen = $derived(panel === "lyrics" || panel === "both");
  // Chosen, but this track has none (#473): the usual layout, until a track that has some. Not on
  // Android, where the lyrics are a page of their own.
  followLyrics(() => !platform.mobile && lyricsChosen);
  let lyricsAway = $state(false);
  /** Track during which the lyrics were opened by hand, until another one plays. */
  let openedOn = $state<TrackId | null>(null);
  $effect.pre(() => {
    if (lyricsTrack() !== openedOn) openedOn = null;
    lyricsAway = lyricsGiveWay(
      untrack(() => lyricsAway),
      openedOn,
    );
  });
  const lyricsOpen = $derived(lyricsChosen && (platform.mobile || !lyricsAway));
  const queueOpen = $derived(panel === "queue" || (panel === "both" && wide));
  const bothOpen = $derived(lyricsOpen && queueOpen);
  const anyOpen = $derived(lyricsOpen || queueOpen);
  /** Android (gitea#173): an open panel replaces the whole view instead of being added below. */
  const sheet = $derived(platform.mobile && anyOpen);
  /** gitea#399, #11: widescreen bars for a hand-picked soundtrack. */
  const scope = $derived(!isRemote && player.soundtrack && ui.settings.easterEggs);

  function toggle(p: "queue" | "lyrics") {
    let lyrics = lyricsChosen;
    let queueShown = queueOpen;
    if (p === "lyrics") {
      lyrics = !lyrics;
      openedOn = lyrics ? lyricsTrack() : null;
      // Open at once, before the answer.
      if (lyrics) lyricsAway = false;
    } else queueShown = !queueShown;
    // Narrow window: opening a panel closes the other one.
    if (!wide && lyrics && queueShown) {
      if (p === "lyrics") queueShown = false;
      else lyrics = false;
    }
    void setNowPlayingPanel(
      lyrics && queueShown ? "both" : lyrics ? "lyrics" : queueShown ? "queue" : null,
    );
  }

  // Any navigation (artist or album link, here or in the queue) closes the view,
  // otherwise the opened page would stay hidden behind it.
  const stackAtOpen = untrack(() => nav.stack);

  // Android (gitea#173): reopening "Now playing" (mini player, notification) shows the cover and
  // the controls, not the last fullscreen panel.
  $effect(() => () => {
    if (platform.mobile) ui.nowPlayingPanel = null;
  });
  $effect(() => {
    if (nav.stack !== stackAtOpen) onNavigate();
  });

  // Android (#191): fade in a top scrim once the cover view scrolls under `.top-actions`.
  let scrolled = $state(false);
  // Exactly at the top: the finger going down closes the view (#439). Further down, even by 1 px, it
  // scrolls.
  let atTop = $state(true);
  /** Share of the 8 px sentinel in view that counts as all of it: less than a tenth of a pixel off. */
  const WHOLE = 0.99;
  let scrollerEl = $state<HTMLElement>();
  let sentinelEl = $state<HTMLElement>();
  $effect(() => {
    if (!platform.mobile || sheet || !scrollerEl || !sentinelEl) {
      scrolled = false;
      atTop = true;
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        scrolled = !entry.isIntersecting;
        atTop = entry.intersectionRatio >= WHOLE;
      },
      { root: scrollerEl, threshold: [0, WHOLE] },
    );
    observer.observe(sentinelEl);
    return () => observer.disconnect();
  });
</script>

<div
  class="now-playing"
  class:lyrics-open={lyricsOpen && !queueOpen}
  class:both-open={bothOpen}
  class:scope
  data-background={background === "theme" ? undefined : background}
  role="dialog"
  aria-modal="true"
  aria-label={t.views.nowPlaying.title}
  use:modal={null}
  use:swipe={{ enabled: platform.mobile && !sheet && atTop, down: onClose, after: "out" }}
>
  <Backdrop context="nowplaying" />
  <!-- gitea#399, #11: hand-picked soundtrack (backend list), the view goes widescreen. The bars stay
       mounted so they can slide out as well as in. -->
  {#if ui.settings.easterEggs}<div class="egg-scope" aria-hidden="true"></div>{/if}
  <div class="top-actions" class:with-panel={anyOpen}>
    <button
      class="lyrics-toggle"
      class:on={lyricsChosen}
      onclick={() => toggle("lyrics")}
      aria-pressed={lyricsChosen}
      aria-label={t.views.nowPlaying.lyrics}
      title={lyricsChosen && lyricsAway ? t.player.lyricsNone : t.views.nowPlaying.lyrics}
    >
      <Icon name="lyrics" size={20} />
    </button>
    <button
      class="queue-toggle"
      class:on={queueOpen}
      onclick={() => toggle("queue")}
      aria-pressed={queueOpen}
      title={t.player.queue}
    >
      <Icon name="queue" size={20} />
    </button>
    {#if !platform.mobile}
      <button
        class="fullscreen-toggle"
        onclick={toggleFullscreen}
        aria-pressed={appWindow.fullscreen}
        title={appWindow.fullscreen
          ? t.views.nowPlaying.exitFullscreen
          : t.views.nowPlaying.fullscreen}
        aria-label={appWindow.fullscreen
          ? t.views.nowPlaying.exitFullscreen
          : t.views.nowPlaying.fullscreen}
      >
        <Icon name={appWindow.fullscreen ? "fullscreenExit" : "fullscreen"} size={20} />
      </button>
    {/if}
    <button class="close" onclick={onClose} title={t.views.nowPlaying.close}>
      <Icon name="close" size={20} />
    </button>
  </div>

  {#if sheet}
    <NowPlayingSheet {current} {lyricsOpen} />
  {:else}
    <div
      class="scroller"
      class:at-top={atTop}
      class:with-panel={anyOpen}
      class:two-panels={bothOpen}
      bind:this={scrollerEl}
    >
      <div class="stage">
        {#if platform.mobile}
          <div class="scroll-sentinel" aria-hidden="true" bind:this={sentinelEl}></div>
        {/if}
        {#if current}
          <NowPlayingTrack
            track={current}
            {upNext}
            {suggestedAt}
            showUpNext={!anyOpen}
            onPlayUpNext={playUpNext}
          />
        {:else if isRemote}
          <div class="remote-status">
            <span class="remote-host">
              <Icon name="devices" size={18} />
              <span>{t.handoff.computer(remoteControl.host ?? "")}</span>
            </span>
            {#if remoteControl.connection === "connecting"}
              <p class="empty">{t.handoff.connecting}</p>
            {:else if remoteControl.connection === "error"}
              <p class="empty">{remoteControl.error}</p>
              <div class="remote-buttons">
                <button class="remote-btn primary" onclick={() => void selectComputer()}>
                  {t.handoff.retry}
                </button>
                <button class="remote-btn" onclick={() => void selectPhone()}>
                  {t.handoff.switchToPhone}
                </button>
              </div>
            {:else}
              <p class="empty">{t.handoff.remoteEmpty}</p>
              <div class="remote-buttons">
                {#if player.currentTrack}
                  <button class="remote-btn primary" onclick={() => void pushToComputer()}>
                    {t.handoff.push}
                  </button>
                {/if}
                <button class="remote-btn" onclick={() => void selectPhone()}>
                  {t.handoff.switchToPhone}
                </button>
              </div>
            {/if}
          </div>
        {:else}
          <p class="empty">{t.views.nowPlaying.empty}</p>
        {/if}
      </div>
      <NowPlayingPanels
        {lyricsOpen}
        {queueOpen}
        {upNext}
        {suggestedAt}
        onPlayUpNext={playUpNext}
        onOpenQueue={() => toggle("queue")}
      />
    </div>
    {#if platform.mobile}
      <div class="top-scrim" class:visible={scrolled} aria-hidden="true"></div>
    {/if}
  {/if}
</div>

<style>
  /* Widescreen factor (#11): 0 without bars, 1 with them. Registered so it can be transitioned:
     bars and inset follow the same value, and a window resize changes `--np-bars` at once
     instead of lagging behind. */
  @property --np-scope {
    syntax: "<number>";
    inherits: true;
    initial-value: 0;
  }

  .now-playing {
    --np-panel-width: 380px;
    /* Aim for a 2.39:1 picture between the bars, capped at 10vh and never leaving less than
       560 px of content; none in the single-column layout (max-width: 900px below). */
    --np-bars: max(0px, min((100vh - 100vw / 2.39) / 2, (100vh - 560px) / 2, 10vh));
    /* Inset of the content: the larger of the theme's own bars (Showing) and the easter egg's. */
    --np-inset: max(var(--np-theme-bars, 0px), var(--np-bars) * var(--np-scope));
    --np-scope: 0;
    transition: --np-scope 1.2s ease-out;
    position: fixed;
    inset: 0;
    z-index: 50;
    overflow: hidden;
    background: var(--bg);
    animation: rise 0.35s cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  /* Seaglass: in a wide window the liked heart, its neighbors and the small text are in the upper
     third, where the shell's veil leaves a light cover as light as them. Denser from there on. */
  :global([data-theme="seaglass"]) .now-playing {
    --ambient-veil: linear-gradient(
      180deg,
      rgb(6 16 18 / 0.35),
      rgb(6 16 18 / 0.68) 30%,
      rgb(6 16 18 / 0.75)
    );
  }

  /* Light variant (#513): dark text, so it is a dark cover that needs a dense veil. */
  :global([data-theme="seaglass"][data-scheme="light"]) .now-playing {
    --ambient-veil: linear-gradient(180deg, rgb(246 251 250 / 0.76), rgb(246 251 250 / 0.86));
  }

  /* Dark Studio over the cover, its own background (#563): the default veil, made for the shell of
     Seaglass, left the small text as light as a white cover. The secondary text is denser too, so that
     the veil still shows the cover. */
  :global([data-theme="studio"][data-scheme="dark"]) .now-playing:not([data-background]) {
    --ambient-veil: linear-gradient(
      180deg,
      color-mix(in srgb, var(--bg) 68%, transparent),
      color-mix(in srgb, var(--bg) 75%, transparent)
    );
    --text-muted: color-mix(in srgb, var(--text) 86%, var(--bg));
  }

  /* The blurred cover chosen in a theme that has its own drawing (#530): a veil in the color of its
     page, pushed away from that of the text, and a denser secondary text, so that a white or a black
     cover leaves every text readable. */
  .now-playing[data-background="cover"] {
    --np-veil-color: color-mix(in srgb, var(--bg) 65%, black);
    --ambient-veil: linear-gradient(
      180deg,
      color-mix(in srgb, var(--np-veil-color) var(--np-veil-top, 76%), transparent),
      color-mix(in srgb, var(--np-veil-color) var(--np-veil, 80%), transparent) 30%
    );
    --text-muted: color-mix(in srgb, var(--text) 86%, var(--bg));
  }

  :global([data-scheme="light"]) .now-playing[data-background="cover"] {
    --np-veil-color: color-mix(in srgb, var(--bg) 50%, white);
    --np-veil-top: 82%;
    --np-veil: 84%;
  }

  /* As in Seaglass below: no accent color can be read over every cover. */
  .now-playing[data-background="cover"] .top-actions {
    --bg-raised: color-mix(in srgb, var(--dialog-bg) 82%, transparent);
    --bg-hover: color-mix(in srgb, var(--text) 8%, var(--bg-raised));
  }

  /* Many themes write it in the accent, which a cover of the same tone would hide. */
  .now-playing[data-background="cover"] :global(.lyrics-line.active) {
    color: var(--text);
  }

  /* A few themes have a fixed color for it, chosen for their own drawing. */
  .now-playing[data-background="cover"] :global(.now-actions .like-button.liked) {
    color: var(--accent-text);
  }

  /* State of the signal path: its card lets the cover through. */
  .now-playing[data-background="cover"] :global(.signal :is(.verdict, .hires-edition-album)) {
    color: color-mix(in oklab, var(--tone) 55%, var(--text));
  }

  .now-playing[data-background="cover"] :global(.signal .culprit .value) {
    color: color-mix(in oklab, var(--stage-tone) 55%, var(--text));
  }

  .now-playing.scope {
    --np-scope: 1;
  }

  :global(:root[data-motion="reduced"]) .now-playing {
    transition: none;
  }

  /* Widescreen (gitea#399): two black bars slide in at the top and bottom, and out when the next
     track is not a soundtrack. The content is inset by as much (`.scroller`, #11). */
  .egg-scope::before,
  .egg-scope::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    /* Above the layout (1), under the top buttons (2, placed after). */
    z-index: 2;
    height: var(--np-bars);
    background: #000;
    pointer-events: none;
  }

  .egg-scope::before {
    top: 0;
    translate: 0 calc((var(--np-scope) - 1) * 100%);
  }

  .egg-scope::after {
    bottom: 0;
    translate: 0 calc((1 - var(--np-scope)) * 100%);
  }

  /* Android: the status bar and the navigation already hold the edges. */
  :global(:root[data-platform="android"]) .now-playing {
    --np-bars: 0px;
  }

  :global(:root[data-platform="android"]) .egg-scope {
    display: none;
  }

  .now-playing.lyrics-open {
    --np-panel-width: 460px;
  }

  /* Lyrics + queue (gitea#119): both columns and the gap between them. */
  .now-playing.both-open {
    --np-panel-width: calc(460px + 16px + 380px);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(24px) scale(0.98);
    }
  }

  .top-actions {
    position: absolute;
    top: 18px;
    right: 18px;
    z-index: 2;
    display: flex;
    gap: 8px;
  }

  .close,
  .fullscreen-toggle,
  .queue-toggle,
  .lyrics-toggle {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    color: var(--text);
    background: var(--bg-raised);
  }

  .close:hover,
  .fullscreen-toggle:hover,
  .queue-toggle:hover,
  .lyrics-toggle:hover {
    background: var(--bg-hover);
  }

  .queue-toggle.on,
  .lyrics-toggle.on {
    color: var(--accent-text);
  }

  /* Seaglass: they lie on the blurred cover, lightest up here. A nearly opaque plate instead of the
     usual white wash, since no accent color can be read over every cover. */
  :global([data-theme="seaglass"]) .top-actions {
    --bg-raised: color-mix(in srgb, var(--dialog-bg) 82%, transparent);
    --bg-hover: color-mix(in srgb, var(--top-hover, white) 8%, var(--bg-raised));
  }

  :global([data-theme="seaglass"][data-scheme="light"]) .top-actions {
    --top-hover: var(--text);
  }

  /* Scrolling: the whole view, or each column when the queue is on the right. Inset between
     the widescreen bars (#11). */
  .scroller {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    height: 100%;
    padding-block: var(--np-inset);
    overflow: auto;
  }

  .stage {
    position: relative;
    display: grid;
    min-width: 0;
  }

  .scroll-sentinel {
    position: absolute;
    top: 0;
    left: 0;
    width: 1px;
    height: 8px;
    pointer-events: none;
  }

  .top-scrim {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    z-index: 1;
    height: calc(var(--safe-top) + 76px);
    pointer-events: none;
    background: linear-gradient(
      to bottom,
      var(--bg) 0%,
      var(--bg) calc(var(--safe-top) + 28px),
      color-mix(in srgb, var(--bg) 75%, transparent) calc(var(--safe-top) + 52px),
      transparent 100%
    );
    opacity: 0;
    transition: opacity 0.18s ease;
  }

  .top-scrim.visible {
    opacity: 1;
  }

  .empty {
    margin: auto;
    color: var(--text-muted);
  }

  .remote-status {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    max-width: 360px;
    margin: auto;
    padding: 24px;
    text-align: center;
  }

  .remote-host {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    color: var(--accent-text);
  }

  .remote-buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 10px;
  }

  .remote-btn {
    padding: 8px 16px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-weight: 600;
    color: var(--text);
    background: var(--bg-raised);
  }

  .remote-btn.primary {
    border-color: transparent;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  /* Easter egg (gitea#399), Cyberpunk theme: nothing playing, the screen shows fixed TV snow
     (SVG noise, no animation). */
  :global(:root[data-eggs][data-theme="cyberpunk"]) .empty {
    display: grid;
    place-items: center;
    width: min(100%, 360px);
    aspect-ratio: 4 / 3;
    padding: 16px;
    border: 1px solid var(--border);
    background:
      linear-gradient(rgb(0 0 0 / 0.35), rgb(0 0 0 / 0.35)),
      url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='120'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='1.4' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix type='saturate' values='0'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E");
    color: #e6f7ff;
    text-shadow: 0 0 6px #000;
  }

  @media (max-width: 900px) {
    .now-playing {
      --np-bars: 0px;
    }
  }

  @media (min-width: 901px) {
    .scroller.with-panel {
      grid-template-columns: minmax(0, 1fr) var(--np-panel-width);
      grid-template-rows: minmax(0, 1fr);
      overflow: hidden;
    }

    .scroller.two-panels {
      grid-template-columns: minmax(0, 1fr) 460px 380px;
    }

    .with-panel .stage {
      min-height: 0;
      overflow: auto;
    }

    /* The buttons stay above the cover, not on the panel. */
    .top-actions.with-panel {
      right: calc(var(--np-panel-width) + 34px);
    }
  }

  :global([data-theme="studio"]) .close,
  :global([data-theme="studio"]) .fullscreen-toggle,
  :global([data-theme="studio"]) .queue-toggle,
  :global([data-theme="studio"]) .lyrics-toggle {
    border-radius: 0;
  }

  /* Android (gitea#24): fullscreen under the system bars; the volume goes through the phone's
     keys. */
  :global(:root[data-platform="android"]) .top-actions {
    top: calc(var(--safe-top) + 8px);
    right: 12px;
    touch-action: none;
  }

  /* Swipe down to close (#439), from the top of the page only: there, `pan-down` leaves the browser
     the scroll towards the bottom (the finger going up) and gives us the finger going down. The
     cover takes the horizontal swipes, nothing here scrolls sideways: a cover on its way out must
     not make the page wider. */
  :global(:root[data-platform="android"]) .scroller {
    overflow-x: hidden;
    touch-action: pan-y;
  }

  :global(:root[data-platform="android"]) .scroller.at-top {
    touch-action: pan-down;
  }

  /* Only during the gesture: nothing is moved, nor made a layer of its own, at rest. */
  :global(:root:not([data-motion="reduced"]))
    .now-playing:is(:global(.swiping), :global(.swipe-release)) {
    translate: 0 var(--swipe-y, 0);
  }

  .now-playing:global(.swipe-release) {
    transition: translate 180ms ease;
  }
</style>
