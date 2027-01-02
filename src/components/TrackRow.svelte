<script lang="ts">
  import type { Track } from "../lib/ipc";
  import { coverSmall, formatTime, fullTitle } from "../lib/format";
  import { go } from "../lib/stores/nav.svelte";
  import {
    closeMenu,
    menu,
    menuPosition,
    openMenu,
    type MenuEntry,
  } from "../lib/stores/menu.svelte";
  import { trackMenu } from "../lib/trackMenu";
  import { enqueueTrack } from "../lib/enqueueTrack";
  import Icon, { type IconName } from "./Icon.svelte";
  import LaterRowButton from "./LaterRowButton.svelte";
  import LikeButton from "./LikeButton.svelte";
  import NowBars from "./NowBars.svelte";
  import { t } from "../lib/i18n.svelte";
  import { platform } from "../lib/platform.svelte";
  import { swipe } from "../lib/swipe";
  import { eggs } from "../lib/eggs/eggs.svelte";
  import { parsecs } from "../lib/eggs/playback";

  let {
    track,
    number,
    showCover = true,
    showArtists = true,
    showHires = true,
    active = false,
    compact = false,
    actions = true,
    onPlay,
    onRemove,
    onMoveUp,
    onMoveDown,
    onRemoveFromPlaylist,
    highlighted = false,
    addedBy,
    laterButton = false,
    note,
    noteIcon,
    place,
    selected = false,
    selecting = false,
    onSelect,
    selectionMenu,
  }: {
    track: Track;
    /** Number shown before the title (position in the album or playlist). */
    number?: number;
    /** Cover at the start of the row (useless on an album page: the number is there instead, and
     *  the play button takes its place on hover). */
    showCover?: boolean;
    /** Artists and HI-RES badge: off when the album's header already says the same. */
    showArtists?: boolean;
    showHires?: boolean;
    /** Current track (gitea#241): tinted background, accent bar, equalizer replacing cover / number. */
    active?: boolean;
    /** Narrow variant (queue panel): without the album column. */
    compact?: boolean;
    /** "Play next" / "Add to queue" / "Radio" buttons (or "Remove" if `onRemove`); "…" stays. */
    actions?: boolean;
    onPlay?: () => void;
    onRemove?: () => void;
    /** Manual queue row: "Move up" / "Move down" in the menu (gitea#80). */
    onMoveUp?: () => void;
    onMoveDown?: () => void;
    /** Row of one of your playlists: "Remove from this playlist" in the menu. */
    onRemoveFromPlaylist?: () => void;
    /** Track designated by a pasted link (gitea#203): marked and brought to the center of the screen. */
    highlighted?: boolean;
    /** Manual queue during a Jam (gitea#25): guest who added the track. */
    addedBy?: string;
    /** "Later" list (gitea#249): filled bookmark next to the heart, to remove the track in one click. */
    laterButton?: boolean;
    /** Short note under the artists (listen count from the statistics, gitea#326). */
    note?: string;
    noteIcon?: IconName;
    /** Place in a list whose rows are not all in the page (#345), for screen readers. */
    place?: { index: number; of: number };
    /** Track checked in the multiple selection (gitea#332). */
    selected?: boolean;
    /** Selection in progress in the list: on Android, a tap checks instead of playing. */
    selecting?: boolean;
    /** List that allows selection: `toggle` (Ctrl+click, tap), `extend` (Shift+click). */
    onSelect?: (how: "toggle" | "extend") => void;
    /** Menu of a selected track: actions on the whole selection. */
    selectionMenu?: () => MenuEntry[];
  } = $props();

  $effect(() => {
    if (highlighted) rowEl?.scrollIntoView({ block: "center" });
  });

  let rowEl = $state<HTMLElement>();
  let moreButton = $state<HTMLButtonElement>();
  const menuOpen = $derived(!!rowEl && menu.open?.owner === rowEl);

  // The same entries on right click and on the "…" button (gitea#52).
  function entries() {
    if (selected && selectionMenu) return selectionMenu();
    return trackMenu(track, {
      onPlay,
      onRemove,
      onMoveUp,
      onMoveDown,
      queueable: actions,
      onRemoveFromPlaylist,
      onSelect: onSelect && (() => onSelect("toggle")),
    });
  }

  function onContextmenu(e: MouseEvent) {
    e.preventDefault();
    const row = e.currentTarget as HTMLElement;
    const focused = row.contains(document.activeElement)
      ? (document.activeElement as HTMLElement)
      : null;
    openMenu({ ...menuPosition(e, focused ?? row), entries: entries(), from: focused, owner: row });
  }

  /** On a button or a link of the row, which does its own thing. */
  const onControl = (e: MouseEvent) =>
    e.target instanceof Element && e.target.closest("button, a, input") !== null;

  // Android (gitea#24): a tap on the row starts the track (double click on desktop), outside
  // buttons and links. A long press emits `contextmenu` and opens the menu.
  // Multiple selection (gitea#332): Ctrl+click and Shift+click on desktop; on Android, during
  // a selection, a tap checks or unchecks instead of playing.
  function onTap(e: MouseEvent) {
    if (onControl(e)) return;
    if (onSelect && !platform.mobile && (e.ctrlKey || e.metaKey || e.shiftKey)) {
      onSelect(e.shiftKey ? "extend" : "toggle");
      return;
    }
    if (!platform.mobile) return;
    if (selecting && onSelect) onSelect("toggle");
    else onPlay?.();
  }

  // Two quick clicks on a button of the row are not a double click on the row (#411).
  function onDblclick(e: MouseEvent) {
    if (!platform.mobile && !selecting && !onControl(e)) onPlay?.();
  }

  // Shift+click must not select the text between two rows.
  function onMousedown(e: MouseEvent) {
    if (onSelect && e.shiftKey && !platform.mobile) e.preventDefault();
  }

  // Android (gitea#174): swiping right adds the track to the queue. Not on the rows of the
  // queue itself nor of "Up next" (without queue actions), nor during a selection.
  const swipeable = $derived(platform.mobile && actions && !onRemove && !selecting);

  const swipeToQueue = () => enqueueTrack(track, false);

  function toggleMore() {
    if (!moreButton) return;
    if (menu.open?.from === moreButton) return closeMenu();
    const rect = moreButton.getBoundingClientRect();
    openMenu({
      x: rect.left,
      y: rect.bottom + 4,
      entries: entries(),
      from: moreButton,
      owner: rowEl,
    });
  }
</script>

<!-- A tap on the row (Android) duplicates the cover's play button (keyboard-accessible). -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<div
  class="row"
  class:active
  class:highlighted
  class:compact
  class:numbered={number !== undefined}
  class:no-cover={!showCover}
  class:menu-open={menuOpen}
  class:swipeable
  class:selected
  bind:this={rowEl}
  use:swipe={{ enabled: swipeable, right: swipeToQueue }}
  role="listitem"
  aria-posinset={place?.index}
  aria-setsize={place?.of}
  aria-current={active ? "true" : undefined}
  ondblclick={onDblclick}
  onclick={onTap}
  onmousedown={onMousedown}
  oncontextmenu={onContextmenu}
>
  {#if number !== undefined}
    <span class="number">
      {#if active}<NowBars />{:else if number === 13 && eggs.date === "friday13"}12<sup class="bis">
          {t.eggs.thirteen}
        </sup>{:else}{number}{/if}
    </span>
  {/if}
  <!-- Android (#277): what the phone never shows is not mounted at all (cover column of a
       list without covers, play button, album, queue buttons, duration): about half of a
       row's nodes, in lists of hundreds of rows. -->
  {#if showCover || !platform.mobile}<div class="cover" class:hidden={!showCover}>
      {#if showCover && track.album.coverUrl}
        <img decoding="async" src={coverSmall(track.album)} alt="" loading="lazy" />
      {/if}
      {#if active && number === undefined}<NowBars />{/if}
      {#if selected}<span class="selected-mark" aria-hidden="true">
          <Icon name="check" size={18} />
        </span>{/if}
      {#if onPlay && !platform.mobile}
        <button class="cover-play" onclick={onPlay} aria-label={t.views.row.play(track.title)}>
          <Icon name="play" size={16} />
        </button>
      {/if}
    </div>{/if}
  <div class="main">
    <span class="title">
      {fullTitle(track)}
      {#if track.explicit}<span class="badge muted">E</span>{/if}
      {#if track.ai}<span class="badge muted">{t.common.ai}</span>{/if}
      {#if track.hires && showHires}<span class="badge">HI-RES</span>{/if}
    </span>
    <!-- Android (gitea#180): artists are not links, the tap falls on the row and starts
         the track; they stay in the menu (long press or "…") and in "Now playing". -->
    {#if showArtists}<span class="sub">
        {#if platform.mobile}{track.artists
            .map((a) => a.name)
            .join(
              ", ",
            )}{:else}{#each track.artists as artist, i (`${i}-${artist.id}`)}{#if i > 0},&nbsp;{/if}{#if artist.id > 0}<button
                class="link"
                onclick={() => go({ name: "artist", id: artist.id })}
              >
                {artist.name}
              </button>{:else}<span>{artist.name}</span>{/if}{/each}{/if}
      </span>{/if}
    {#if addedBy}<span class="added-by">{t.jam.addedBy(addedBy)}</span>{/if}
    {#if note}<span class="note" title={note}>
        {#if noteIcon}<Icon name={noteIcon} size={12} filled />{/if}<span class="note-text">
          {note}
        </span>
      </span>{/if}
  </div>
  {#if !compact && !platform.mobile}
    <span class="album">
      {#if track.album.id > 0}
        <button class="link" onclick={() => go({ name: "album", id: track.album.id })}>
          {track.album.title}
        </button>
      {:else}
        <span>{track.album.title}</span>
      {/if}
    </span>
  {/if}
  <div class="actions">
    {#if !actions}
      <!-- menu only -->
    {:else if onRemove}
      <button onclick={onRemove} title={t.menu.removeFromQueue}>
        <Icon name="close" size={16} />
      </button>
    {:else if !platform.mobile}
      <button
        class="queue-action"
        onclick={() => enqueueTrack(track, true)}
        title={t.menu.playNext}
      >
        <Icon name="playNext" size={16} />
      </button>
      <button
        class="queue-action"
        onclick={() => enqueueTrack(track, false)}
        title={t.menu.addToQueue}
      >
        <Icon name="add" size={16} />
      </button>
      <button
        class="queue-action"
        onclick={() => go({ name: "radio", seed: "track", id: track.id })}
        title={t.menu.trackRadio}
      >
        <Icon name="radio" size={16} />
      </button>
    {/if}
    <button
      class="more"
      bind:this={moreButton}
      onclick={toggleMore}
      title={t.views.row.more}
      aria-label={t.views.row.more}
      aria-haspopup="menu"
      aria-expanded={menuOpen && menu.open?.from === moreButton}
    >
      <Icon name="more" size={16} />
    </button>
    {#if laterButton}
      <LaterRowButton trackId={track.id} />
    {/if}
    <LikeButton {track} />
  </div>
  <!-- gitea#399: search "kessel", the durations briefly turn into parsecs. -->
  {#if !platform.mobile}
    <span class="duration">
      {eggs.search === "kessel"
        ? t.eggs.parsecs(parsecs(track.duration))
        : formatTime(track.duration)}
    </span>
  {/if}
</div>

<style>
  .row {
    --row-cover: 40px;
    display: grid;
    grid-template-columns: var(--row-cover) minmax(0, 2fr) minmax(0, 1fr) auto 48px;
    align-items: center;
    gap: 12px;
    padding: 6px 10px;
    border-radius: var(--radius);
    /* Off-screen rows neither laid out nor painted (lists of thousands of tracks, gitea#88). The
       reserved height is that of one row's content (the cover; the margins come on top), `auto`
       then keeps the measured height. Contains the paint: nothing in a row must overflow its frame. */
    content-visibility: auto;
    contain-intrinsic-size: auto var(--row-cover);
  }

  .row.numbered {
    grid-template-columns: 24px var(--row-cover) minmax(0, 2fr) minmax(0, 1fr) auto 48px;
  }

  .row.compact.numbered {
    grid-template-columns: 24px var(--row-cover) minmax(0, 1fr) auto 48px;
  }

  /* Album page: no cover, and no empty column in its place. The number and the play button share
     the first one. */
  .row.compact.no-cover {
    grid-template-columns: 28px minmax(0, 1fr) auto 40px;
    padding-block: 4px;
  }

  .row.no-cover :is(.number, .cover) {
    grid-area: 1 / 1;
  }

  .row.no-cover .cover.hidden {
    width: 28px;
    background: none;
  }

  .row.no-cover .cover-play {
    place-items: center end;
    background: none;
    color: var(--accent-text);
  }

  :global(:root:not([data-platform="android"]))
    .row.no-cover:is(:hover, .menu-open, .selected)
    .number,
  .row.no-cover:has(:global(.cover-play:focus-visible)) .number {
    visibility: hidden;
  }

  .number {
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
  }

  /* Friday the 13th (gitea#399): track 13 becomes "12 bis", like hotel floors. */
  .bis {
    font-size: 0.65em;
    white-space: nowrap;
  }

  .link:hover {
    color: var(--text);
    text-decoration: underline;
  }

  .row.compact {
    grid-template-columns: var(--row-cover) minmax(0, 1fr) auto 40px;
  }

  .row:hover,
  .row.menu-open {
    background: var(--bg-hover);
  }

  .row.highlighted {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    box-shadow: inset 3px 0 0 var(--accent);
  }

  /* Current track (gitea#241): the title's only color got lost in some themes. */
  .row.active {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    box-shadow: inset 3px 0 0 var(--accent);
  }

  .row.active:hover,
  .row.active.menu-open {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  .row.active .title {
    color: var(--accent-text);
  }

  /* Multiple selection (gitea#332): stronger background than the current row, full edge and
     check mark on the cover. */
  .row.selected,
  .row.selected:hover {
    --selected-accent: color-mix(in oklab, var(--accent-text) 60%, var(--text));
    --selected-muted: color-mix(in oklab, var(--text-muted) 35%, var(--text));
    background: color-mix(in srgb, var(--accent) 24%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-text) 60%, transparent);
  }

  /* On that background, the accent and the secondary text fell under 4.5:1 in most themes: what the
     row contains takes them closer to the color of the text (#513). Through the tokens, so that it
     also holds for what a theme colors itself; what it tints behind a text there takes
     `var(--selected-accent, var(--accent))`. Not on the cover, where the check mark is white on the
     accent. */
  .row.selected > :not(.cover) {
    --accent-text: var(--selected-accent);
    --text-muted: var(--selected-muted);
  }

  .selected-mark {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: grid;
    place-items: center;
    color: #fff;
    background: color-mix(in srgb, var(--accent) 70%, rgb(0 0 0 / 0.4));
    pointer-events: none;
  }

  .cover.hidden .selected-mark {
    place-items: center end;
    color: var(--accent-text);
    background: none;
  }

  /* No cover: the check mark has no background to hide the play button with (#348). Only one of
     the two shows, the button when the keyboard is on it. */
  .row.no-cover.selected .cover-play:not(:focus-visible),
  .row.no-cover:has(:global(.cover-play:focus-visible)) .selected-mark {
    opacity: 0;
  }

  /* On the cover: dark veil and light bars, centered. */
  .cover :global(.now-bars) {
    position: absolute;
    inset: 0;
    width: auto;
    height: auto;
    padding: 13px 12px;
    color: #fff;
    background: rgb(0 0 0 / 0.5);
  }

  /* The play button takes the place on hover (desktop: on Android, `:hover` stays
     stuck after a tap and the button is hidden). */
  :global(:root:not([data-platform="android"])) .row:hover .cover :global(.now-bars),
  .row.menu-open .cover :global(.now-bars) {
    visibility: hidden;
  }

  .cover {
    position: relative;
    width: var(--row-cover);
    height: var(--row-cover);
    border-radius: 4px;
    overflow: hidden;
    background: var(--bg-raised);
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cover-play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text);
    background: rgb(0 0 0 / 0.55);
    opacity: 0;
  }

  .row:hover .cover-play,
  .row.menu-open .cover-play,
  .cover-play:focus-visible {
    opacity: 1;
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .note {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .added-by {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    color: var(--accent-text);
  }

  /* The title keeps the row's size and color: it is what the row is about. */
  .title,
  .sub,
  .album {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .sub,
  .album,
  .duration {
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    gap: 4px;
  }

  /* Buttons visible on hover; a filled heart stays shown. */
  .actions > :global(*) {
    opacity: 0;
  }

  .row:hover .actions > :global(*),
  .actions:focus-within > :global(*),
  .row.menu-open .actions > :global(*),
  .actions > :global(.like-button.liked) {
    opacity: 1;
  }

  .actions button {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
  }

  .actions button:hover {
    color: var(--text);
    background: var(--border);
  }

  .duration {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  /* Compact rows (#529, Settings › Display, desktop): title and artists on one line, smaller cover.
     Not in the queue nor in "Up next" (`.compact` with a cover): too narrow for both on one line. */
  :global(:root[data-track-rows="compact"]) .row:is(:not(.compact), .no-cover) {
    --row-cover: 28px;
    padding-block: 2px;
  }

  :global(:root[data-track-rows="compact"]) .row:is(:not(.compact), .no-cover) .main {
    flex-direction: row;
    align-items: baseline;
    gap: 10px;
  }

  /* Too long together: the title keeps the larger share, and the artists always have some. Shares
     rather than `flex-shrink`, which took the whole width of a short name next to a long title. */
  :global(:root[data-track-rows="compact"])
    .row:is(:not(.compact), .no-cover)
    .main
    > .title:has(+ .sub) {
    flex: none;
    max-width: 70%;
  }

  :global(:root[data-track-rows="compact"])
    .row:is(:not(.compact), .no-cover)
    .main:has(> .note)
    > .title:has(+ .sub) {
    max-width: 50%;
  }

  :global(:root[data-track-rows="compact"])
    .row:is(:not(.compact), .no-cover)
    .main:has(> .note)
    > .sub {
    flex: none;
    max-width: 30%;
  }

  /* No room for three texts (narrow window, queue open): the note is what its page is about, the
     artists are still in the menu. */
  :global(:root[data-track-rows="compact"]) .row:is(:not(.compact), .no-cover) .main:has(> .note) {
    container: noted / inline-size;
  }

  @container noted (max-width: 260px) {
    :global(:root[data-track-rows="compact"])
      .row:is(:not(.compact), .no-cover)
      .main:has(> .note)
      > .sub {
      display: none;
    }
  }

  /* The roles of a credit can be long: one line, whole in the tooltip. */
  :global(:root[data-track-rows="compact"]) .row:is(:not(.compact), .no-cover) .main > .note {
    min-width: 0;
  }

  :global(:root[data-track-rows="compact"]) .row:is(:not(.compact), .no-cover) .main .note-text {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  :global(:root[data-track-rows="compact"]) .row:not(.compact) .cover :global(.now-bars) {
    padding: 8px 7px;
  }

  /* Android (gitea#24): no hover. "…" and the heart stay shown; the queue buttons
     (also in the menu), the album and the duration make room for the title. */
  :global(:root[data-platform="android"]) .row,
  :global(:root[data-platform="android"]) .row.compact {
    grid-template-columns: 40px minmax(0, 1fr) auto;
    gap: 10px;
    padding: 6px 4px;
  }

  :global(:root[data-platform="android"]) .row.numbered,
  :global(:root[data-platform="android"]) .row.compact.numbered {
    grid-template-columns: 22px 40px minmax(0, 1fr) auto;
  }

  /* Album page: no cover column, and the same height with or without artists. */
  :global(:root[data-platform="android"]) .row.compact.no-cover.numbered {
    grid-template-columns: 22px minmax(0, 1fr) auto;
    min-height: 48px;
  }

  /* With a finger, the touched row keeps `:hover` until the next tap elsewhere: no
     hover background. The current row keeps its own (gitea#291: starting a track erased its background
     until the next tap, on Pause for example). */
  :global(:root[data-platform="android"]) .row:hover:not(.menu-open, .active, .selected) {
    background: none;
  }

  :global(:root[data-platform="android"]) .row.active:hover:not(.menu-open, .selected) {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  :global(:root[data-platform="android"]) .actions > :global(*) {
    opacity: 1;
  }

  :global(:root[data-platform="android"]) .actions button {
    padding: 8px;
  }

  /* Swipe right = add to the queue (gitea#174). Vertical scrolling stays with the
     browser; the row content follows the finger (`--swipe-x`, set by `swipe`) and
     reveals a "+", in the accent color once the threshold is crossed. Nothing is
     transformed outside the gesture: no stacking context added to rows at rest. */
  .row.swipeable {
    position: relative;
    touch-action: pan-y;
  }

  .row:is(:global(.swiping), :global(.swipe-release)) > * {
    transform: translateX(var(--swipe-x, 0px));
  }

  .row:global(.swipe-release) > * {
    transition: transform 180ms ease;
  }

  .row:is(:global(.swiping), :global(.swipe-release))::before {
    content: "+";
    position: absolute;
    top: 50%;
    left: 14px;
    translate: 0 -50%;
    font-size: 28px;
    font-weight: 300;
    line-height: 1;
    color: var(--text-muted);
    opacity: var(--swipe-fade, 0);
  }

  .row:global(.swipe-armed)::before {
    color: var(--accent-text);
    font-weight: 600;
  }

  .row:global(.swipe-armed) {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
</style>
