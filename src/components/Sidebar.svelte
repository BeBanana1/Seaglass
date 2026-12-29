<script lang="ts">
  import type { AlbumRef, Pin } from "../lib/ipc";
  import { current, replace, type Route } from "../lib/stores/nav.svelte";
  import { pinKey, togglePin, ui } from "../lib/stores/ui.svelte";
  import { pinLabel, pinRoute, pinTab } from "../lib/pins";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";
  import { feed } from "../lib/stores/feed.svelte";
  import Icon from "./Icon.svelte";
  import SidebarCover from "./SidebarCover.svelte";

  let {
    coverAlbum,
    onOpenNowPlaying,
  }: {
    /** Album whose cover shows at the bottom (#470); `null`: the player bar has it. */
    coverAlbum: AlbumRef | null;
    onOpenNowPlaying: () => void;
  } = $props();

  // The settings and the search are in the header (#466, #467).
  const entries: {
    key: "home" | "feed" | "library";
    route: Route;
    match: Route["name"][];
  }[] = [
    { key: "home", route: { name: "home" }, match: ["home"] },
    { key: "feed", route: { name: "feed" }, match: ["feed"] },
    {
      key: "library",
      route: { name: "library", tab: "playlists" },
      match: ["library", "stats", "recap", "smart", "customSmart", "folder"],
    },
  ];

  const route = $derived(current());
  /** A pinned list is the current page: it, not Library, gets `aria-current` (#113). */
  const pinCurrent = $derived(ui.settings.pins.some(pinActive));

  function pinActive(pin: Pin): boolean {
    const r = route;
    switch (pin.kind) {
      case "playlist":
        return r.name === "playlist" && r.uuid === pin.uuid;
      case "mix":
        return r.name === "mix" && r.id === pin.id;
      case "smart":
        return r.name === "smart" && r.list === pin.list;
      case "customSmart":
        return r.name === "customSmart" && r.id === pin.id;
      default:
        return r.name === "library" && r.tab === pinTab(pin);
    }
  }

  async function unpin(pin: Pin) {
    try {
      await togglePin(pin);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
</script>

<nav class="sidebar-nav">
  {#each entries as entry (entry.key)}
    {@const active = entry.match.includes(route.name)}
    <button
      class:active
      aria-current={active && !pinCurrent ? "page" : undefined}
      onclick={() => replace(entry.route)}
    >
      <Icon name={entry.key} size={18} filled={active} />
      <span class="nav-label">{t.common.nav[entry.key]}</span>
      {#if entry.key === "feed" && feed.unseen > 0}
        <!-- The bare number reads as "Feed 1": a screen reader gets "1 new" instead. -->
        <span class="nav-badge" title={t.views.feed.unseen(feed.unseen)}>
          <span aria-hidden="true">{feed.unseen > 99 ? "99+" : feed.unseen}</span>
          <span class="sr-only">{t.views.feed.unseen(feed.unseen)}</span>
        </span>
      {/if}
    </button>
    {#if entry.route.name === "library" && ui.settings.pins.length > 0}
      <div class="pins">
        <span class="pins-title">{t.library.pinned}</span>
        {#each ui.settings.pins as pin (pinKey(pin))}
          <div class="pin" class:active={pinActive(pin)}>
            <button
              class="pin-open"
              aria-current={pinActive(pin) ? "page" : undefined}
              onclick={() => replace(pinRoute(pin))}
              title={pinLabel(pin)}
            >
              {pinLabel(pin)}
            </button>
            <button
              class="pin-remove"
              onclick={() => unpin(pin)}
              title={t.library.unpin}
              aria-label={t.library.unpinItem(pinLabel(pin))}
            >
              <Icon name="close" size={14} />
            </button>
          </div>
        {/each}
      </div>
    {/if}
  {/each}
  {#if coverAlbum}<SidebarCover album={coverAlbum} {onOpenNowPlaying} />{/if}
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-sizing: border-box;
    height: 100%;
    padding: 16px 10px;
    border-right: 1px solid var(--border);
  }

  button {
    padding: 8px 12px;
    border-radius: var(--radius);
    text-align: left;
    font-weight: 500;
    color: var(--text-muted);
  }

  button:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  nav > button {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .nav-label {
    flex: 1;
    min-width: 0;
  }

  button.active {
    color: var(--text);
    background: var(--bg-raised);
  }

  /* Feed news not yet seen (gitea#415). */
  .nav-badge {
    flex: none;
    min-width: 18px;
    padding: 1px 6px;
    box-sizing: border-box;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  /* The pins scroll on their own: the entries stay in view. */
  .pins {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    margin-top: 14px;
    overflow-y: auto;
  }

  .pins-title {
    padding: 0 12px 4px;
    font-family: var(--meta-family);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .pin {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
  }

  .pin:hover {
    background: var(--bg-hover);
  }

  .pin.active {
    color: var(--text);
    background: var(--bg-raised);
  }

  .pin-open {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .pin-open:hover,
  .pin-remove:hover {
    background: none;
  }

  /* The row's color, which themes with an accent background set (#113). */
  .pin.active .pin-open {
    color: inherit;
  }

  .pin-remove {
    display: flex;
    padding: 6px;
    visibility: hidden;
  }

  .pin:hover .pin-remove,
  .pin-remove:focus-visible {
    visibility: visible;
  }
</style>
