<!-- Settings page: one section per tab, in `settings/`. Every value comes from the backend. -->
<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { commands, events } from "../lib/ipc";
  import { replace, SETTINGS_SECTIONS, type SettingsSection } from "../lib/stores/nav.svelte";
  import { t } from "../lib/i18n.svelte";
  import { platform } from "../lib/platform.svelte";
  import { playbackSettingsChanged } from "../lib/stores/palette.svelte";
  import { fail, SettingsState } from "./settings/state.svelte";
  import Themes from "./settings/Themes.svelte";
  import Display from "./settings/Display.svelte";
  import PlaybackOutput from "./settings/PlaybackOutput.svelte";
  import PlaybackListening from "./settings/PlaybackListening.svelte";
  import Connections from "./settings/Connections.svelte";
  import System from "./settings/System.svelte";
  import Data from "./settings/Data.svelte";
  import About from "./settings/About.svelte";

  let { section, onLogout }: { section: SettingsSection; onLogout?: () => void } = $props();

  // Android (gitea#24): no audio output or cache (mpv settings), quality chosen among TIDAL's
  // tiers (gitea#366), no window, launch at startup or updates (desktop settings).
  const desktop = $derived(!platform.mobile);

  let tabs = $state<HTMLElement>();

  // Phone: the tabs scroll sideways, the open one may be off the screen (link from outside).
  $effect(() => {
    void section;
    tabs?.querySelector(".active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  // Shared by the tabs, for as long as this page is mounted.
  const s = new SettingsState();

  /** What a tab shows, read from the backend. Page closed: neither the value nor the error
   *  concerns anyone (#540). */
  let closed = false;
  onDestroy(() => (closed = true));
  function read<T>(request: Promise<T>, show: (value: T) => void) {
    request.then(
      (value) => !closed && show(value),
      (e) => !closed && fail(e),
    );
  }

  /** Nothing to reread before the Playback tab is opened: it reads the settings itself. */
  const rereadPlayback = () => {
    if (section === "playback" || s.playback !== null) void s.loadPlayback();
  };

  // Exclusive mode changed from the palette (gitea#412): reread, otherwise the next setting
  // saved here would put the old value back.
  $effect(() => {
    if (playbackSettingsChanged.count > 0) untrack(rereadPlayback);
  });

  // Output device profile applied by the backend (gitea#416): normalization and exclusive mode
  // may have changed.
  $effect(() => {
    let unlisten: (() => void) | undefined;
    let alive = true;
    void events.onPlaybackSettings(rereadPlayback).then((u) => {
      if (alive) unlisten = u;
      else u();
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  });

  $effect(() => {
    if (section === "playback" && s.playback === null) s.loadPlayback();
    if (section === "system" && s.autostart === null && desktop) s.loadAutostart();
  });

  $effect(() => {
    if (section === "playback" && desktop) {
      read(commands.exclusiveSupport(), (v) => (s.exclusiveSupport = v));
    }
  });

  $effect(() => {
    if (section === "connections") {
      if (desktop) read(commands.discordAvailable(), (v) => (s.discordAvailable = v));
      read(commands.lastfmAvailable(), (v) => (s.lastfmAvailable = v));
    } else if (section === "system" && desktop) {
      read(commands.globalShortcutsStatus(), (st) => (s.globalShortcutsAvailable = st.available));
    } else if (section === "about") {
      if (desktop) read(commands.updatesAvailable(), (v) => (s.updatesAvailable = v));
      read(commands.updateServer(), (v) => (s.updateServer = v));
    }
  });

  $effect(() => {
    if (section !== "system" || desktop) return;
    const load = () => read(commands.linkHandling(), (v) => (s.links = v));
    load();
    // Back from the system setting: the state may have changed.
    const onVisible = () => document.visibilityState === "visible" && load();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  });

  // Android (gitea#492): quality lowered by the battery right now. Reread when the settings
  // change (`playback` replaced) and on return to the foreground (battery, power saver).
  $effect(() => {
    if (section !== "playback" || desktop || s.playback === null) return;
    const load = () => read(commands.qualityCap(), (v) => (s.qualityCap = v));
    load();
    const onVisible = () => document.visibilityState === "visible" && load();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  });

  // Desktop (gitea#187): the check answers before the installer has finished downloading.
  $effect(() => {
    const ready = events.onUpdateReady(() => {
      if (s.updateCheck === "downloading") s.updateCheck = "ready";
    });
    const failed = events.onUpdateFailed((message) => {
      if (s.updateCheck !== "downloading") return;
      s.updateCheck = "idle";
      fail(t.settings.checkFailed(message));
    });
    return () => {
      void ready.then((f) => f());
      void failed.then((f) => f());
    };
  });
</script>

<section class="settings">
  <h1>{t.settings.title}</h1>
  <div class="tabs" role="tablist" bind:this={tabs}>
    {#each SETTINGS_SECTIONS as id (id)}
      <button
        role="tab"
        aria-selected={id === section}
        class:active={id === section}
        onclick={() => replace({ name: "settings", section: id })}
      >
        {t.settings.sections[id]}
      </button>
    {/each}
  </div>

  {#if section === "themes"}
    <Themes />
  {:else if section === "display"}
    <Display />
  {:else if section === "playback"}
    <PlaybackOutput {s} />
    <PlaybackListening {s} />
  {:else if section === "connections"}
    <Connections {s} />
  {:else if section === "system"}
    <System {s} />
  {:else if section === "data"}
    <Data {s} />
  {:else}
    <About {s} {onLogout} />
  {/if}
</section>

<style>
  .settings {
    padding: 24px;
    max-width: 1040px;
  }

  h1 {
    margin: 0 10px;
    font-size: 26px;
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 16px 10px 20px;
  }

  .tabs button {
    padding: 6px 14px;
    border-radius: 999px;
    color: var(--text-muted);
    background: var(--bg-raised);
  }

  .tabs button.active {
    color: var(--bg);
    background: var(--text);
  }

  /* Android (gitea#24): tabs on one row, which scrolls with the finger. */
  :global(:root[data-platform="android"]) .tabs {
    flex-wrap: nowrap;
    overflow-x: auto;
    scrollbar-width: none;
  }

  :global(:root[data-platform="android"]) .tabs button {
    flex-shrink: 0;
    white-space: nowrap;
  }

  /* Studio: sharp corners. */
  :global([data-theme="studio"]) .tabs button {
    border-radius: 0;
  }
</style>
