<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import { events } from "./lib/ipc";
  import { initPlayer, pageShown, player } from "./lib/stores/player.svelte";
  import { initQueue } from "./lib/stores/queue.svelte";
  import { initToasts, noticeCrash, pushToast } from "./lib/stores/toasts.svelte";
  import { initLikes, loadLikes } from "./lib/stores/likes.svelte";
  import { initJam } from "./lib/stores/jam.svelte";
  import JamDialog from "./components/JamDialog.svelte";
  import WhatsNew from "./components/WhatsNew.svelte";
  import { initWhatsNew, openWhatsNew, whatsNew } from "./lib/stores/whatsNew.svelte";
  import { canDismissDialog } from "./lib/modal";
  import { initLater, loadLater } from "./lib/stores/later.svelte";
  import { initFeed } from "./lib/stores/feed.svelte";
  import { loadHome, readHomeCopy } from "./lib/stores/home.svelte";
  import { loadFolders } from "./lib/stores/folders.svelte";
  import { loadLibrary } from "./lib/stores/library.svelte";
  import { loadLibraryTree } from "./lib/stores/libraryTree.svelte";
  import { followCover, initUi, openLyricsPanel, themeOptions, ui } from "./lib/stores/ui.svelte";
  import { initActions, runAction, setActionContext } from "./lib/actions";
  import { togglePalette } from "./lib/stores/palette.svelte";
  import CommandPalette from "./components/CommandPalette.svelte";
  import { initLanguage, t } from "./lib/i18n.svelte";
  import { openTrackInfo } from "./lib/stores/trackInfo.svelte";
  import { coverView } from "./lib/stores/coverView.svelte";
  import { platform } from "./lib/platform.svelte";
  import { shortcutLabel } from "./lib/shortcuts";
  import { coverLarge } from "./lib/format";
  import { coverInSidebar, SIDEBAR_COVER_ROOM } from "./lib/sidebarCover";
  import { initWindow } from "./lib/stores/window.svelte";
  import { initBackButton } from "./lib/backButton";
  import { back, canGoBack, current, go, openSettings } from "./lib/stores/nav.svelte";
  import { Shell } from "./app/shell.svelte";
  import { canClose, closeTop } from "./app/back";
  import { listenOutside, openShared } from "./app/outside";
  import { ScrollMemory } from "./app/scrollMemory";
  import { lazyViews, loadLazyViews, loadLazyViewsWhenIdle } from "./app/lazyViews.svelte";
  import { initKeyboard } from "./app/typing.svelte";
  import {
    onContextmenu,
    onFocusChange,
    onKeydown,
    onMouseSideButton,
    onPaste,
    runMenuAction,
  } from "./app/windowEvents";
  import Login from "./views/Login.svelte";
  import Home from "./views/Home.svelte";
  import Feed from "./views/Feed.svelte";
  import Search from "./views/Search.svelte";
  import Library from "./views/Library.svelte";
  import Stats from "./views/Stats.svelte";
  import SmartList from "./views/SmartList.svelte";
  import CustomSmartList from "./views/CustomSmartList.svelte";
  import { initBlindTest } from "./lib/stores/blindTest.svelte";
  import { loadLinkedComputer } from "./lib/stores/handoff.svelte";
  import { initRemoteControl } from "./lib/stores/remoteControl.svelte";
  import Folder from "./views/Folder.svelte";
  import Album from "./views/Album.svelte";
  import Artist from "./views/Artist.svelte";
  import Contributor from "./views/Contributor.svelte";
  import Playlist from "./views/Playlist.svelte";
  import Mix from "./views/Mix.svelte";
  import Queue from "./views/Queue.svelte";
  import NowPlaying from "./views/NowPlaying.svelte";
  import Backdrop from "./components/backdrops/Backdrop.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import PlayerBar from "./components/PlayerBar.svelte";
  import LyricsCaption from "./components/LyricsCaption.svelte";
  import BottomNav from "./components/BottomNav.svelte";
  import MiniPlayer from "./components/MiniPlayer.svelte";
  import SelectionBar from "./components/SelectionBar.svelte";
  import { selection } from "./lib/stores/selection.svelte";
  import Toasts from "./components/Toasts.svelte";
  import RemoteVolumeHud from "./components/RemoteVolumeHud.svelte";
  import TrackAnnouncer from "./components/TrackAnnouncer.svelte";
  import DemoBanner from "./components/DemoBanner.svelte";
  import UpdatePrompt from "./components/UpdatePrompt.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import PlaylistPicker from "./components/PlaylistPicker.svelte";
  import FolderPicker from "./components/FolderPicker.svelte";
  import TrackInfo from "./components/TrackInfo.svelte";
  import CoverView from "./components/CoverView.svelte";
  import Icon from "./components/Icon.svelte";
  import LazyPending from "./components/LazyPending.svelte";
  import EggMark from "./components/EggMark.svelte";
  import EggLayer from "./components/EggLayer.svelte";
  import EndCard from "./components/EndCard.svelte";
  import { eggs, initEggs } from "./lib/eggs/eggs.svelte";
  import { romanVersion } from "./lib/eggs/registry";

  const shell = new Shell();
  let main = $state<HTMLElement>();

  // Action registry (gitea#412): what it cannot do without `App` (panels, session).
  setActionContext({
    loggedIn: () => shell.signedIn,
    openNowPlaying: () => (shell.nowPlayingOpen = true),
    closeNowPlaying: () => (shell.nowPlayingOpen = false),
    toggleQueue: () => (shell.queueOpen = !shell.queueOpen),
  });

  onMount(async () => {
    if (platform.mobile) {
      initBackButton(
        () => canClose(shell),
        () => closeTop(shell),
      );
      initKeyboard(shell.typing);
    }
    void initActions();
    const homeCopy = readHomeCopy();
    await Promise.all([
      initLanguage(),
      initUi(),
      initPlayer(),
      initQueue(),
      initToasts(),
      initLikes(),
      initLater(),
      initFeed(),
      initWindow(),
      initJam(),
      initBlindTest(),
      initRemoteControl(),
      initWhatsNew(),
    ]);
    initEggs();
    void events.onSessionLost(shell.loseSession);
    await shell.start(await homeCopy);
    loadLazyViewsWhenIdle();
    void noticeCrash();
    // Global "Like" shortcut (gitea#413): run here, through the action registry.
    if (!platform.mobile) {
      void events.onGlobalShortcut((action) => {
        if (action === "like") runAction("play.like");
      });
      // Menu bar of macOS (#371).
      void events.onMenuAction((action) => runMenuAction(shell, action));
    }
    listenOutside(shell);
    if ((import.meta.env.DEV || __DEMO__) && !("__TAURI_INTERNALS__" in window)) {
      const view = (await import("./lib/mock")).initialView();
      if (view.route) go(view.route);
      shell.nowPlayingOpen = view.nowPlaying;
      shell.queueOpen = view.queue;
      ui.nowPlayingPanel =
        view.lyrics && view.queue ? "both" : view.lyrics ? "lyrics" : view.queue ? "queue" : null;
      if (view.trackInfo && player.state.track) openTrackInfo(player.state.track);
      shell.driveOpen = view.drive;
      if (view.palette) togglePalette();
      // The view the URL asks for is on screen: the accessibility audit waits for it (#221).
      await loadLazyViews();
      await tick();
      document.documentElement.dataset.preview = "ready";
    }
  });

  // Hearts: loaded at every sign-in (one request for the whole library).
  $effect(() => {
    if (shell.session) {
      loadLikes();
      loadLater();
      if (platform.mobile) void loadLinkedComputer();
      // Opened before the session was restored (#310): what could not be read then. Nothing is
      // asked twice for a page that is being read or is up to date.
      untrack(() => {
        const page = current();
        if (page.name === "home") void loadHome();
        else if (page.name === "library") {
          void loadLibrary(page.tab);
          if (page.tab === "playlists") void loadFolders();
        }
        loadLibraryTree();
      });
    }
  });

  // Color of the current cover, used by the themes (`--album`).
  const albumColor = $derived(player.currentTrack?.album.color);
  $effect(() => {
    const color = albumColor;
    // Not run again when a setting changes: `ui` applies those itself.
    untrack(() => followCover(color));
  });

  // Desktop: the cover is in the sidebar or in the player bar, never in both (#470).
  const roomForCover = new MediaQuery(SIDEBAR_COVER_ROOM);
  // On its own: `player.state` changes 4 times per second, this almost never.
  const blindTest = $derived(player.state.blindTest);
  const sidebarAlbum = $derived.by(() => {
    // First: with the setting off (the default), nothing else is followed.
    if (!themeOptions().sidebarCover) return null;
    const album = player.currentTrack?.album;
    if (!album) return null;
    const inSidebar = coverInSidebar({
      roomy: roomForCover.current,
      signedIn: shell.signedIn,
      blindTest,
      coverUrl: coverLarge(album),
    });
    return inSidebar ? album : null;
  });

  /** Desktop: the current line of the lyrics above the player bar (#474). */
  const captioned = $derived(ui.settings.lyricsCaption && shell.signedIn && !platform.mobile);

  // What's new after an update (#515): by itself once, over the page and nothing else.
  $effect(() => {
    if (!shell.ready || !shell.signedIn || whatsNew.unseen.length === 0) return;
    if (shell.nowPlayingOpen || shell.driveOpen || blindTest || canDismissDialog()) return;
    untrack(openWhatsNew);
  });

  // Animated backgrounds (Acidwave) only move during playback, and while someone can see them: a
  // minimized or covered window keeps playing (#544).
  $effect(() => {
    document.documentElement.dataset.playing = String(player.playing && pageShown());
  });

  // Every page opens at the top; Back and Forward return to where it was left. Read before the
  // page is replaced (`$effect.pre`), set once the new one is in place.
  const scroll = new ScrollMemory();
  $effect.pre(() => {
    void current();
    untrack(() => main && scroll.leave(main.scrollTop));
  });
  $effect(() => {
    const entry = current();
    if (main) scroll.enter(entry, main);
  });

  // Driving mode covers the screen: without its code, back to the page and its button.
  $effect(() => {
    if (!shell.driveOpen || !platform.mobile) return;
    void lazyViews.drive.load().then((loaded) => {
      if (loaded) return;
      shell.driveOpen = false;
      pushToast({ level: "error", message: lazyViews.drive.error ?? "" });
    });
  });

  // Closed another way (Esc, shortcut, shared link): the mark must not outlive it.
  $effect(() => {
    if (!shell.nowPlayingOpen) shell.nowPlayingFromOutside = false;
  });

  const route = $derived(current());

  /** Where the name in the header leads (#484): signed out, there is no home page. */
  const brandTarget = $derived(shell.signedIn ? t.common.nav.home : t.common.signInPage);

  // gitea#399: on April 1st, the version is written in Roman numerals.
  const version = $derived(
    `v${eggs.date === "aprilFools" ? romanVersion(__APP_VERSION__) : __APP_VERSION__}`,
  );
</script>

<svelte:window
  onkeydown={(e) => onKeydown(shell, e)}
  onpaste={(e) => onPaste(shell, e)}
  oncontextmenu={onContextmenu}
  onmousedown={onMouseSideButton}
  onmouseup={onMouseSideButton}
  onfocusin={(e) => onFocusChange(shell, e)}
  onfocusout={(e) => onFocusChange(shell, e)}
/>

{#if !(shell.nowPlayingOpen && shell.signedIn)}<div class="backdrop-layer"><Backdrop /></div>{/if}
<EggLayer />
<EndCard />

<div class="shell" class:mobile={platform.mobile} class:captioned>
  <header>
    <!-- gitea#399: searching "seaglass" sends a wave across the header once. -->
    {#if eggs.search === "seaglass"}<span class="egg-wave" aria-hidden="true">
        <span></span>
      </span>{/if}
    <div class="left">
      {#if shell.signedIn || route.name === "settings"}
        <button
          class="back"
          onclick={back}
          disabled={!canGoBack()}
          aria-label={t.common.back}
          title={t.common.backHint}
        >
          <Icon name="back" size={16} />
        </button>
      {/if}
      <!-- Name and version on the same baseline, centered together on the buttons (gitea#183). -->
      <span class="wordmark">
        <!-- Shortcuts to Home and About (#484). Plain text on the sign-in page, which the name would
             lead to, and on Android, where two targets do not fit in the bar. -->
        {#if !platform.mobile && (shell.signedIn || route.name === "settings")}
          <button
            class="brand display"
            onclick={shell.goHome}
            aria-label={t.common.brandLabel(brandTarget)}
            title={brandTarget}
          >
            Seaglass<EggMark />
          </button>
        {:else}
          <span class="brand display">Seaglass<EggMark /></span>
        {/if}
        {#if platform.mobile}
          <span class="version mono">{version}</span>
        {:else}
          <button
            class="version mono"
            onclick={() => openSettings("about")}
            aria-label={t.common.versionLabel(version)}
            title={t.common.versionHint}
          >
            {version}
          </button>
        {/if}
        {#if eggs.date === "groundhog"}<span class="version mono egg-note">
            {t.eggs.groundhog}
          </span>{/if}
      </span>
    </div>
    {#if platform.mobile}
      <!-- Android: navigation at the bottom, settings at the top right (gitea#143), sign-out in Settings › About. -->
      {#if route.name !== "settings"}
        <div class="actions">
          {#if shell.signedIn}
            <button
              class="icon-action"
              onclick={() => (shell.driveOpen = true)}
              aria-label={t.drive.open}
            >
              <Icon name="car" size={22} />
            </button>
          {/if}
          <button
            class="icon-action"
            onclick={() => openSettings()}
            aria-label={t.common.nav.settings}
          >
            <Icon name="settings" size={20} />
          </button>
        </div>
      {/if}
    {:else}
      <!-- The only way in for the search (#467): the palette, whose last row opens the page. -->
      {#if shell.signedIn}
        <button class="search-hint" aria-haspopup="dialog" onclick={() => togglePalette()}>
          <Icon name="search" size={16} />
          <span>{t.common.searchHint}</span>
          <kbd>{platform.mac ? shortcutLabel("palette") : "Ctrl K"}</kbd>
        </button>
      {/if}
      <div class="actions">
        <button
          class="icon-action"
          class:active={route.name === "settings"}
          onclick={() => openSettings()}
          aria-label={t.common.nav.settings}
          aria-current={route.name === "settings" ? "page" : undefined}
          title={t.common.settingsHint}
        >
          <Icon name="settings" size={18} />
        </button>
      </div>
    {/if}
  </header>

  <div
    class="body"
    class:with-nav={shell.signedIn && !platform.mobile}
    class:with-queue={shell.queueOpen && shell.signedIn && !platform.mobile}
  >
    {#if shell.signedIn && !platform.mobile}
      <div class="panel nav">
        <Sidebar coverAlbum={sidebarAlbum} onOpenNowPlaying={() => (shell.nowPlayingOpen = true)} />
      </div>
    {/if}
    <main class="panel" bind:this={main}>
      {#if shell.resuming && shell.restoreError}
        <p class="offline" role="status" title={shell.restoreError}>{t.common.offline}</p>
      {/if}
      {#if !shell.ready}
        <!-- `.boot`: startup screen, which some themes decorate (Ship Computer, gitea#339). -->
        <p class="muted boot">{t.common.loading}</p>
      {:else if route.name === "settings"}
        {@const Settings = lazyViews.settings.component}
        {#if Settings}
          <Settings section={route.section} onLogout={shell.signedIn ? shell.logout : undefined} />
        {:else}<LazyPending view={lazyViews.settings} />{/if}
      {:else if !shell.signedIn}
        <Login
          restoreError={shell.restoreError}
          onLogin={async (s) => {
            await shell.signIn(s);
            if (platform.mobile) void openShared(shell);
          }}
        />
      {:else if route.name === "home"}
        <Home resuming={shell.resuming} />
      {:else if route.name === "feed"}
        <Feed />
      {:else if route.name === "search"}
        <Search />
      {:else if route.name === "library"}
        <Library tab={route.tab} />
      {:else if route.name === "stats"}
        <Stats />
      {:else if route.name === "recap"}
        {@const Recap = lazyViews.recap.component}
        {#if Recap}
          <Recap />
        {:else}<LazyPending view={lazyViews.recap} />{/if}
      {:else if route.name === "smart"}
        <SmartList list={route.list} />
      {:else if route.name === "customSmart"}
        <CustomSmartList id={route.id} />
      {:else if route.name === "blindTest"}
        {@const BlindTest = lazyViews.blindTest.component}
        {#if BlindTest}
          <BlindTest />
        {:else}<LazyPending view={lazyViews.blindTest} />{/if}
      {:else if route.name === "import"}
        {@const Import = lazyViews.import.component}
        {#if Import}
          {#key route.link}<Import link={route.link} />{/key}
        {:else}<LazyPending view={lazyViews.import} />{/if}
      {:else if route.name === "folder"}
        <Folder id={route.id} />
      {:else if route.name === "album"}
        <Album id={route.id} track={route.track} />
      {:else if route.name === "artist"}
        <Artist id={route.id} />
      {:else if route.name === "contributor"}
        <Contributor id={route.id} />
      {:else if route.name === "playlist"}
        <Playlist uuid={route.uuid} />
      {:else if route.name === "mix"}
        <Mix source={{ mix: route.id }} />
      {:else if route.name === "radio"}
        <Mix source={{ seed: route.seed, id: route.id }} />
      {/if}
    </main>
    {#if shell.queueOpen && shell.signedIn && !platform.mobile}
      <div class="panel queue"><Queue /></div>
    {/if}
  </div>

  {#if platform.mobile}
    {#if shell.signedIn && !shell.typing.active}
      {#if selection.count > 0}
        <SelectionBar />
      {:else}
        <MiniPlayer onOpenNowPlaying={() => (shell.nowPlayingOpen = true)} />
      {/if}
      <div class="panel bottom"><BottomNav /></div>
    {/if}
  {:else}
    <div class="player">
      <PlayerBar
        signedIn={shell.signedIn}
        coverElsewhere={sidebarAlbum !== null}
        queueOpen={shell.queueOpen}
        onToggleQueue={() => {
          if (shell.signedIn) shell.queueOpen = !shell.queueOpen;
        }}
        onOpenNowPlaying={() => {
          if (shell.signedIn) shell.nowPlayingOpen = true;
        }}
      />
    </div>
  {/if}
</div>

{#if shell.nowPlayingOpen && shell.signedIn}
  <!-- Not `closeNowPlaying` after a link: opened from the notification, it would put the page the
       track plays from over the one just asked for (#460). -->
  <NowPlaying onClose={shell.closeNowPlaying} onNavigate={() => (shell.nowPlayingOpen = false)} />
{/if}
{#if shell.driveOpen && shell.signedIn && platform.mobile}
  {@const Drive = lazyViews.drive.component}
  <Drive
    onClose={() => (shell.driveOpen = false)}
    onOpen={(target) => {
      shell.driveOpen = false;
      if (JSON.stringify(target) !== JSON.stringify(current())) go(target);
    }}
  />
{/if}
<!-- Not during a blind test, like the cover in the sidebar: the track is known again as soon as a
     round is revealed. `captioned` stays, or the end of the lists would move. -->
{#if captioned && !blindTest && !shell.nowPlayingOpen}
  <LyricsCaption
    queueOpen={shell.queueOpen}
    onOpen={() => {
      openLyricsPanel();
      shell.nowPlayingOpen = true;
    }}
  />
{/if}
{#if shell.signedIn && !platform.mobile && selection.count > 0 && !shell.nowPlayingOpen}
  <SelectionBar />
{/if}
<Toasts />
{#if platform.mobile}<RemoteVolumeHud />{/if}
<TrackAnnouncer />
{#if __DEMO__}<DemoBanner />{/if}
<UpdatePrompt covered={shell.nowPlayingOpen || shell.driveOpen} />
<ContextMenu />
<PlaylistPicker />
<FolderPicker />
<TrackInfo />
{#if coverView.cover}<CoverView cover={coverView.cover} />{/if}
<JamDialog />
<!-- Steps aside for a view opened from outside (notification, link), then comes back. -->
{#if whatsNew.open && !shell.nowPlayingOpen && !shell.driveOpen}<WhatsNew />{/if}
{#if shell.signedIn && !platform.mobile}<CommandPalette />{/if}

<style>
  /* The theme's own background (empty for Studio and Atelier). */
  .backdrop-layer {
    position: fixed;
    inset: 0;
    z-index: -1;
  }

  .shell {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) var(--player-height);
    gap: var(--shell-gap);
    height: 100%;
    padding: var(--shell-gap);
  }

  /* Android: the page goes under the system bars, the header and the navigation avoid them.
     Rows: header, page, mini player (missing without a track), navigation. */
  .shell.mobile {
    --mobile-gap: min(var(--shell-gap), 6px);
    display: flex;
    flex-direction: column;
    gap: var(--mobile-gap);
    padding: calc(var(--safe-top) + 6px) var(--mobile-gap) 0;
  }

  .shell.mobile .body {
    flex: 1;
  }

  .shell.mobile header {
    position: relative;
    min-height: 48px;
    padding: 0 8px;
  }

  /* Android (gitea#183): name centered in the bar, version below it. Centered on the header and
     not between its neighbors: Back and Settings are 36 px wide, and Settings is missing on
     its own page. */
  .shell.mobile .wordmark {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    flex-direction: column;
    align-items: center;
    gap: 0;
    line-height: 1.15;
    pointer-events: none;
  }

  .shell.mobile .version {
    font-size: 10px;
  }

  .shell.mobile .back {
    width: 36px;
    height: 36px;
  }

  /* Page margins (24 px on desktop) brought down to a phone's width. */
  .shell.mobile main > :global(*) {
    padding: 16px 12px;
  }

  /* The keyboard covers the page without resizing it (edge to edge, gitea#251): the end of a
     list can still be scrolled above it (#277). */
  .shell.mobile main {
    padding-bottom: var(--keyboard-inset, 0px);
  }

  .shell.mobile .bottom {
    margin: 0 calc(-1 * var(--mobile-gap));
    border-right: none;
    border-bottom: none;
    border-left: none;
    border-radius: var(--panel-radius) var(--panel-radius) 0 0;
  }

  /* Round like the Back button, opposite it, and never cut by the theme (`--control-clip`). */
  .icon-action {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    color: var(--text-muted);
    background: var(--bg-raised);
  }

  /* The page it opens is shown: a ring, not the color alone. */
  .icon-action.active {
    color: var(--accent-text);
    box-shadow: inset 0 0 0 1.5px currentColor;
  }

  .shell.mobile .icon-action {
    width: 36px;
    height: 36px;
  }

  .shell.mobile .actions {
    gap: 8px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 8px;
  }

  /* Desktop: the search in the middle of the window, whatever the width of its neighbors. A wide
     wordmark in a narrow window pushes it aside rather than going under it. */
  .shell:not(.mobile) header {
    display: grid;
    grid-template-columns: minmax(max-content, 1fr) minmax(0, min(460px, 40vw)) minmax(
        max-content,
        1fr
      );
    gap: 16px;
  }

  .shell:not(.mobile) .actions {
    grid-column: 3;
    justify-self: end;
  }

  .left {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .wordmark {
    display: flex;
    align-items: baseline;
    gap: 10px;
    white-space: nowrap;
  }

  .back {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    color: var(--text-muted);
    background: var(--bg-raised);
  }

  .back:hover:not(:disabled) {
    color: var(--text);
  }

  .back:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .brand {
    position: relative;
    font-size: 17px;
    color: var(--accent-text);
  }

  /* Easter eggs (gitea#399): color of the name on some days, stronger than the themes'. */
  :global(:root[data-date-egg="halloween"]) .brand {
    color: #ff7a1a;
    -webkit-text-fill-color: #ff7a1a;
  }

  :global(:root[data-date-egg="jazz"]) .brand {
    color: #3f6fd8;
    -webkit-text-fill-color: #3f6fd8;
  }

  /* Searching "sorceleur": the name shakes briefly, like a medallion. */
  :global(:root[data-egg="witcher"]) .brand {
    animation: egg-shake 0.5s linear 2;
  }

  @keyframes egg-shake {
    0%,
    100% {
      translate: 0;
    }
    20%,
    60% {
      translate: -1.5px 0;
    }
    40%,
    80% {
      translate: 1.5px 0;
    }
  }

  /* December 21st: frost on the edges of the header. */
  :global(:root[data-date-egg="winter"]) header {
    box-shadow:
      inset 0 3px 6px -3px rgb(220 240 255 / 0.7),
      inset 0 -3px 6px -3px rgb(220 240 255 / 0.5);
  }

  header {
    position: relative;
  }

  .egg-wave {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    border-radius: inherit;
  }

  .egg-wave span {
    position: absolute;
    inset: 0 auto 0 0;
    width: 40%;
    background: linear-gradient(
      90deg,
      transparent,
      color-mix(in oklab, var(--accent) 22%, transparent) 45%,
      color-mix(in oklab, var(--accent) 35%, transparent) 50%,
      transparent
    );
    translate: -100% 0;
    animation: egg-wave 1.6s ease-in-out 1 forwards;
  }

  @keyframes egg-wave {
    to {
      translate: 260% 0;
    }
  }

  .shell.mobile .egg-note {
    display: none;
  }

  :global(:root[data-motion="reduced"]) .egg-wave {
    display: none;
  }

  :global(:root[data-motion="reduced"][data-egg="witcher"]) .brand {
    animation: none;
  }

  .version {
    position: relative;
    font-size: 11px;
    color: var(--text-muted);
  }

  /* Same look as the text they replace (#484). */
  .wordmark button {
    padding: 0;
  }

  /* Easier to aim at than the text alone. `::after` belongs to the themes. */
  .wordmark button::before {
    content: "";
    position: absolute;
    inset: -6px -5px;
  }

  /* Not the color: some themes fill the name with a gradient. */
  button.brand:hover {
    opacity: 0.8;
  }

  button.version:hover {
    color: var(--text);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 18px;
    color: var(--text-muted);
  }

  .actions button:hover:not(.active) {
    color: var(--text);
  }

  .search-hint {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 5px 10px 5px 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    color: var(--text-muted);
    background: var(--bg-raised);
    clip-path: var(--control-clip);
  }

  .search-hint:hover {
    color: var(--text);
  }

  .search-hint span {
    flex: 1;
    overflow: hidden;
    text-align: left;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  kbd {
    flex: none;
    padding: 1px 6px;
    border-radius: 4px;
    font-family: var(--font-mono);
    font-size: 10px;
    white-space: nowrap;
    background: var(--bg-hover);
  }

  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--shell-gap);
    min-height: 0;
  }

  .body.with-nav {
    grid-template-columns: 210px minmax(0, 1fr);
  }

  .body.with-nav.with-queue {
    grid-template-columns: 210px minmax(0, 1fr) 340px;
  }

  main {
    overflow: auto;
    min-height: 0;
  }

  /* The last rows of a page can be scrolled above the lyrics (#474). As long as the option is on,
     whatever plays: the end of a list must not move at each track. */
  .shell.captioned {
    --caption-end: 72px;
  }

  .shell.captioned main {
    padding-bottom: var(--caption-end);
  }

  .nav,
  .queue {
    min-height: 0;
    overflow: hidden;
  }

  .player {
    min-height: 0;
  }

  .player :global(footer) {
    height: 100%;
  }

  .muted {
    padding: 20px;
    color: var(--text-muted);
  }

  .offline {
    margin: 24px 34px 0;
    padding: 8px 12px;
    border-left: 3px solid var(--accent);
    border-radius: 6px;
    font-size: 13px;
    color: var(--text-muted);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }

  .shell.mobile main > .offline {
    margin: 16px 22px 0;
    padding: 8px 12px;
  }

  /* Studio and Atelier: flat areas separated by rules. */
  :global([data-theme="studio"]) header,
  :global([data-theme="atelier"]) header {
    padding: 10px 18px;
    border-bottom: 1px solid var(--border);
  }

  :global([data-theme="studio"]) .nav,
  :global([data-theme="atelier"]) .nav {
    border-right: 1px solid var(--border);
  }

  :global([data-theme="studio"]) .queue,
  :global([data-theme="atelier"]) .queue {
    border-left: 1px solid var(--border);
  }

  :global([data-theme="studio"]) .brand {
    font-family: var(--font-mono);
    font-size: 13px;
    letter-spacing: 0.2em;
    text-transform: uppercase;
  }

  :global([data-theme="studio"]) .back,
  :global([data-theme="studio"]) .icon-action,
  :global([data-theme="studio"]) .search-hint,
  :global([data-theme="studio"]) kbd {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .brand {
    font-size: 22px;
    font-style: italic;
    color: var(--text);
  }

  :global([data-theme="atelier"]) .search-hint {
    background: transparent;
  }
</style>
