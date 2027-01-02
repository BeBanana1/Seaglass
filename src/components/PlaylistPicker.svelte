<script lang="ts">
  // "Add to a playlist" (gitea#4): your playlists, filter, creation of a new one.
  // Opened by `openPlaylistPicker` (lib/stores/playlistPicker.svelte.ts).
  import { untrack } from "svelte";
  import { commands, type PlaylistSummary } from "../lib/ipc";
  import { normalize } from "../lib/trackOrder";
  import { t } from "../lib/i18n.svelte";
  import { refreshLibrary } from "../lib/stores/library.svelte";
  import {
    closePlaylistPicker,
    notePlaylistChange,
    picker,
    type PickerRequest,
  } from "../lib/stores/playlistPicker.svelte";
  import { folders, loadFolders } from "../lib/stores/folders.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import Icon from "./Icon.svelte";
  import { modal } from "../lib/modal";

  let playlists = $state<PlaylistSummary[] | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  let creating = $state(false);
  let newTitle = $state("");
  /** Opening whose request is under way: the dialog may be closed and opened again meanwhile, for
   *  other tracks, and that one neither waits for it nor closes with it (#415). */
  let working = $state.raw<PickerRequest | null>(null);
  const busy = $derived(working !== null && working === picker.request);
  let filterInput = $state<HTMLInputElement>();
  let titleInput = $state<HTMLInputElement>();

  // Reloaded on every opening: an added track changes the counters.
  $effect(() => {
    const req = picker.request;
    if (!req) return;
    let stale = false;
    playlists = null;
    error = null;
    query = "";
    creating = false;
    newTitle = "";
    commands
      .ownPlaylists()
      .then((p) => {
        if (!stale) playlists = p;
      })
      .catch((e) => {
        if (!stale) error = String(e);
      });
    // Untracked (#400): it reads and writes `loading`, so the dialog would reset when the folders
    // arrive, and read them again for ever if they cannot be read.
    untrack(() => void loadFolders());
    requestAnimationFrame(() => filterInput?.focus());
    return () => {
      stale = true;
    };
  });

  $effect(() => {
    if (creating) requestAnimationFrame(() => titleInput?.focus());
  });

  const shown = $derived.by(() => {
    const q = normalize(query.trim());
    const all = playlists ?? [];
    return q ? all.filter((p) => normalize(p.title).includes(q)) : all;
  });

  // Folders (gitea#331): without a filter, your playlists outside folders, then those of each folder
  // under its name. Without folders (or during a filter), a single list, without headers.
  const groups = $derived.by(
    (): { key: string; name: string | null; playlists: PlaylistSummary[] }[] => {
      const list = folders.items ?? [];
      if (query.trim() || list.length === 0) return [{ key: "", name: null, playlists: shown }];
      const filed = new Set(list.flatMap((f) => f.playlists));
      const grouped = list
        .map((f) => ({
          key: f.id,
          name: f.name,
          playlists: shown.filter((p) => f.playlists.includes(p.uuid)),
        }))
        .filter((g) => g.playlists.length > 0);
      return [
        { key: "", name: null, playlists: shown.filter((p) => !filed.has(p.uuid)) },
        ...grouped,
      ];
    },
  );

  function changed(uuid?: string) {
    if (uuid) notePlaylistChange(uuid);
    // The library counters changed (and the list, after a creation).
    refreshLibrary("playlists");
  }

  function done(request: PickerRequest, uuid: string) {
    changed(uuid);
    if (picker.request === request) closePlaylistPicker();
  }

  function answered(request: PickerRequest) {
    if (working === request) working = null;
  }

  async function add(playlist: PlaylistSummary) {
    const request = picker.request;
    if (!request || busy) return;
    working = request;
    try {
      const added = await commands.addToPlaylist(playlist.uuid, request.trackIds);
      const skipped = request.trackIds.length - added;
      const p = t.library.picker;
      const message =
        added === 0
          ? p.already(playlist.title)
          : request.trackIds.length === 1
            ? p.addedOne(playlist.title)
            : p.addedMany(added, playlist.title, skipped);
      pushToast({ level: "info", message });
      done(request, playlist.uuid);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
      // Some of the tracks may have gone in before the failure (#294).
      changed(playlist.uuid);
    } finally {
      answered(request);
    }
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const request = picker.request;
    const title = newTitle.trim();
    if (!request || !title || busy) return;
    working = request;
    try {
      const uuid = await commands.createPlaylist(title, request.trackIds);
      pushToast({ level: "info", message: t.library.picker.created(title) });
      done(request, uuid);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
      // The playlist may exist, without all its tracks.
      changed();
    } finally {
      answered(request);
    }
  }

  /** Esc, and Back on Android: leaves the new playlist's form first. */
  function dismiss() {
    if (creating) creating = false;
    else closePlaylistPicker();
  }
</script>

{#if picker.request}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div
    class="picker-backdrop"
    onclick={(e) => e.target === e.currentTarget && closePlaylistPicker()}
  >
    <div
      class="playlist-picker"
      role="dialog"
      aria-modal="true"
      aria-labelledby="picker-title"
      use:modal={dismiss}
      tabindex="-1"
    >
      <!-- Not a `header`: a second banner for screen readers (#540). -->
      <div class="head">
        <div>
          <h3 id="picker-title" class="display">{t.library.picker.title}</h3>
          <p class="sub">{picker.request.label}</p>
        </div>
        <button class="close" onclick={closePlaylistPicker} aria-label={t.common.close}>
          <Icon name="close" />
        </button>
      </div>

      <input
        class="picker-filter"
        type="text"
        placeholder={t.library.picker.filter}
        bind:value={query}
        bind:this={filterInput}
        aria-label={t.library.picker.filter}
      />

      {#if creating}
        <form class="picker-new-form" onsubmit={create}>
          <input
            type="text"
            placeholder={t.library.picker.newName}
            maxlength="200"
            bind:value={newTitle}
            bind:this={titleInput}
            aria-label={t.library.picker.newNameLabel}
          />
          <button class="primary" type="submit" disabled={busy || !newTitle.trim()}>
            {t.library.picker.create}
          </button>
        </form>
      {:else}
        <button class="picker-item picker-new" onclick={() => (creating = true)} disabled={busy}>
          <span class="thumb"><Icon name="add" /></span>
          <span class="name">{t.library.picker.newPlaylist}</span>
        </button>
      {/if}

      <div class="list" aria-busy={busy}>
        {#if error}
          <p class="error">{error}</p>
        {:else if !playlists}
          <p class="sub">{t.common.loading}</p>
        {:else if playlists.length === 0}
          <p class="sub">{t.library.picker.none}</p>
        {:else if shown.length === 0}
          <p class="sub">{t.library.picker.noMatch(query.trim())}</p>
        {:else}
          {#each groups as group (group.key)}
            {#if group.name !== null}
              <p class="picker-folder"><Icon name="folder" size={14} /> {group.name}</p>
            {/if}
            {#each group.playlists as playlist (playlist.uuid)}
              <button class="picker-item" onclick={() => add(playlist)} disabled={busy}>
                <span class="thumb">
                  {#if playlist.imageUrl}<img
                      decoding="async"
                      src={playlist.imageUrl}
                      alt=""
                      loading="lazy"
                    />{:else}<Icon name="queue" />{/if}
                </span>
                <span class="name">{playlist.title}</span>
                {#if playlist.numberOfTracks !== null}
                  <span class="count">{t.common.tracks(playlist.numberOfTracks)}</span>
                {/if}
              </button>
            {/each}
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .picker-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: grid;
    /* The height of the window, not of the content: the dialog's `max-height` is a share
       of it (#576). */
    grid-template-rows: minmax(0, 1fr);
    place-items: center;
    padding: 24px;
    background: rgb(0 0 0 / 0.45);
  }

  .playlist-picker {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(440px, 100%);
    max-height: min(620px, 100%);
    padding: 18px;
    border: var(--dialog-border);
    border-radius: var(--dialog-radius);
    color: var(--text);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--dialog-shadow);
  }

  .playlist-picker:focus {
    outline: none;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  h3 {
    margin: 0;
    font-size: 20px;
  }

  .sub {
    margin: 2px 0 0;
    font-size: 13px;
    color: var(--text-muted);
  }

  .close {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
  }

  .close:hover {
    color: var(--text);
  }

  input {
    width: 100%;
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    background: var(--bg-raised);
    font: inherit;
  }

  .picker-new-form {
    display: flex;
    gap: 8px;
  }

  .picker-new-form .primary {
    padding: 0 16px;
    border-radius: 999px;
    font-weight: 600;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .picker-new-form .primary:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .list {
    display: flex;
    flex-direction: column;
    min-height: 120px;
    overflow-y: auto;
  }

  .picker-item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 8px;
    border-radius: var(--radius);
    text-align: left;
  }

  .picker-item:hover:not(:disabled),
  .picker-item:focus-visible {
    background: var(--bg-hover);
  }

  .picker-item:disabled {
    cursor: progress;
  }

  .thumb {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 4px;
    color: var(--text-muted);
    background: var(--bg-raised);
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .picker-new .thumb {
    color: var(--accent-text);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .count {
    flex-shrink: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .error {
    color: var(--danger);
  }

  .picker-folder {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 12px 8px 4px;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  :global([data-theme="studio"]) input,
  :global([data-theme="studio"]) .picker-new-form .primary {
    border-radius: 0;
  }
</style>
