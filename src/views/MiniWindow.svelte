<script lang="ts">
  // Desktop mini player (gitea#384): the only view of the `mini` window, in place of the app.
  // It shows the player state and sends its commands, nothing else; Rust opens and
  // closes the window, and shows the main window again when it closes. The lyrics (#477) are on the
  // side Rust chose when it made the window taller.
  import { onMount, untrack } from "svelte";
  import { commands, events, type LyricsSide } from "../lib/ipc";
  import { followPosition, initPlayer, player } from "../lib/stores/player.svelte";
  import { initLikes, loadLikes } from "../lib/stores/likes.svelte";
  import { initQueue } from "../lib/stores/queue.svelte";
  import { followCover, initUi } from "../lib/stores/ui.svelte";
  import { initLanguage, t } from "../lib/i18n.svelte";
  import { coverSmall, fullTitle } from "../lib/format";
  import { pressed } from "../lib/shortcuts";
  import Icon from "../components/Icon.svelte";
  import LikeButton from "../components/LikeButton.svelte";
  import Lyrics from "../components/Lyrics.svelte";
  import SuggestionMark from "../components/SuggestionMark.svelte";

  let onTop = $state(true);
  let ratio = $state(0);
  let lyricsOpen = $state(false);
  /** Kept once closed: the window only shrinks afterwards, the controls stay on their edge. */
  let lyricsAbove = $state(false);

  const track = $derived(player.currentTrack);
  const s = $derived(player.state);
  const playing = $derived(!s.paused && !s.idle);

  function placeLyrics(side: LyricsSide | null) {
    lyricsOpen = side !== null;
    if (side) lyricsAbove = side === "above";
  }

  onMount(() => {
    let alive = true;
    /** The lyrics changed since: the side asked for at the start may be the former one. */
    let changed = false;
    const listening = events.onMiniPlayerLyrics((side) => {
      changed = true;
      placeLyrics(side);
    });
    void (async () => {
      const side = await listening.then(() => commands.miniPlayerLyrics()).catch(() => null);
      if (alive && !changed) placeLyrics(side);
    })();
    void (async () => {
      await Promise.all([initLanguage(), initUi(), initPlayer(), initQueue(), initLikes()]);
      if (!alive) return;
      void loadLikes();
      const top = await commands.miniPlayerOnTop().catch(() => true);
      if (alive) onTop = top;
    })();
    return () => {
      alive = false;
      void listening.then((stop) => stop());
    };
  });

  // Color of the current cover, picked up by the themes (`--album`), as in the app.
  $effect(() => {
    const color = player.currentTrack?.album.color;
    // Not run again when a setting changes: `ui` applies those itself.
    untrack(() => followCover(color));
  });

  // Frame loop only while playing (gitea#88).
  $effect(() => {
    const duration = player.state.duration;
    return followPosition((p) => (ratio = duration ? Math.min(p / duration, 1) : 0));
  });

  function back() {
    void commands.closeMiniPlayer().catch(() => {});
  }

  async function toggleOnTop() {
    onTop = await commands.setMiniPlayerOnTop(!onTop).catch(() => onTop);
  }

  function toggleLyrics() {
    void commands.setMiniPlayerLyrics(!lyricsOpen).catch(() => {});
  }

  // No toasts in this window: a refused command changes nothing on screen.
  const send = (command: Promise<unknown>) => void command.catch(() => {});

  function onKeydown(e: KeyboardEvent) {
    const target = e.target instanceof Element ? e.target : null;
    if (e.key === "Escape" || pressed(e) === "mini") {
      e.preventDefault();
      back();
    } else if (e.key === " " && !target?.closest("button")) {
      e.preventDefault();
      send(commands.togglePause());
    }
  }
</script>

<svelte:window onkeydown={onKeydown} oncontextmenu={(e) => e.preventDefault()} />

<!-- Borderless window: it is moved by dragging the background or the text of the
     controls; the lyrics take the clicks for themselves. -->
<div class="mini" class:above={lyricsAbove}>
  <div class="bar" data-tauri-drag-region>
    <button class="cover" ondblclick={back} title={t.player.miniBack}>
      {#if track?.album.coverUrl}<img src={coverSmall(track.album)} alt="" />{/if}
    </button>

    <div class="body" data-tauri-drag-region>
      <div class="top" data-tauri-drag-region>
        <div class="meta" data-tauri-drag-region>
          {#if track}
            <span class="title" data-tauri-drag-region>{fullTitle(track)}</span>
            <span class="artist" data-tauri-drag-region>
              <SuggestionMark />{track.artists.map((a) => a.name).join(", ")}
            </span>
          {:else}
            <span class="artist" data-tauri-drag-region>{t.player.nothingPlaying}</span>
          {/if}
        </div>
        <button
          class="tool"
          class:on={onTop}
          onclick={toggleOnTop}
          title={t.player.miniOnTop}
          aria-pressed={onTop}
        >
          <Icon name="pin" size={15} filled={onTop} />
        </button>
        <button class="tool" onclick={back} title={t.player.miniBack}>
          <Icon name="fullscreen" size={15} />
        </button>
      </div>

      <div class="controls" data-tauri-drag-region>
        <button
          onclick={() => send(commands.previous())}
          disabled={!s.track}
          title={t.player.previous}
        >
          <Icon name="previous" size={18} />
        </button>
        <button
          class="play"
          onclick={() => send(commands.togglePause())}
          disabled={!s.track}
          aria-label={playing ? t.player.pause : t.player.play}
          title={playing ? t.player.pauseHint : t.player.playHint}
        >
          <Icon name={playing ? "pause" : "play"} size={18} filled />
        </button>
        <button onclick={() => send(commands.next())} disabled={!s.hasNext} title={t.player.next}>
          <Icon name="next" size={18} />
        </button>
        <span class="extras" data-tauri-drag-region>
          <button
            class="tool"
            class:on={lyricsOpen}
            onclick={toggleLyrics}
            title={t.views.nowPlaying.lyrics}
            aria-label={t.views.nowPlaying.lyrics}
            aria-pressed={lyricsOpen}
          >
            <Icon name="lyrics" size={17} />
          </button>
          {#if track}<LikeButton {track} size={17} />{/if}
        </span>
      </div>
    </div>

    <div class="progress" style:--ratio={ratio}></div>
  </div>
  {#if lyricsOpen}<div class="words"><Lyrics compact /></div>{/if}
</div>

<style>
  :global(html),
  :global(body) {
    overflow: hidden;
  }

  /* Sizes of `mini_player/placement.rs`: 112 px of controls, border included, and 84 px of lyrics.
     Fixed, so that nothing moves in the few milliseconds when the window has not followed yet. */
  .mini {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    color: var(--text);
    background: var(--dialog-bg, var(--bg));
    border: 1px solid var(--border);
    user-select: none;
  }

  /* The controls on the bottom edge, the lyrics above them. */
  .mini.above {
    flex-direction: column-reverse;
  }

  .bar {
    position: relative;
    display: flex;
    flex: 0 0 110px;
    align-items: center;
    gap: 12px;
    padding: 12px;
  }

  .words {
    display: flex;
    flex: 0 0 84px;
    flex-direction: column;
  }

  .cover {
    flex-shrink: 0;
    width: 86px;
    height: 86px;
    padding: 0;
    border-radius: var(--radius-card, 6px);
    overflow: hidden;
    background: var(--bg-raised);
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: space-between;
    align-self: stretch;
    min-width: 0;
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 2px;
  }

  .meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .artist {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: 600;
  }

  .artist {
    font-size: 12px;
    color: var(--text-muted);
  }

  button {
    display: grid;
    place-items: center;
    color: var(--text-muted);
  }

  button:hover:not(:disabled) {
    color: var(--text);
  }

  button:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .tool {
    padding: 4px;
  }

  .tool.on {
    color: var(--accent-text);
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .controls > button {
    padding: 4px;
  }

  .play {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .play:hover:not(:disabled) {
    color: var(--accent-contrast);
    background: var(--accent-strong);
  }

  .extras {
    display: flex;
    gap: 2px;
    margin-left: auto;
  }

  .progress {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 3px;
    background: linear-gradient(
      to right,
      var(--accent) calc(var(--ratio) * 100%),
      transparent calc(var(--ratio) * 100%)
    );
  }
</style>
