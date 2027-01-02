<script lang="ts">
  import { untrack } from "svelte";
  import { commands, type ListPlan, type PlaylistPage, type TrackId } from "../lib/ipc";
  import { formatLongDuration, fullTitle, playlistSubtitle } from "../lib/format";
  import { undoListChanges } from "../lib/listChanges";
  import {
    filterTracks,
    listTracks,
    playContext,
    PLAYLIST_DEFAULT_SORT,
    sortTracks,
    viewKey,
    type SortKey,
    type TrackSort,
  } from "../lib/trackOrder";
  import PageHeader from "../components/PageHeader.svelte";
  import TrackList from "../components/TrackList.svelte";
  import TrackTools from "../components/TrackTools.svelte";
  import PlaylistEditor from "../components/PlaylistEditor.svelte";
  import CleanupDialog from "../components/CleanupDialog.svelte";
  import {
    isPinned,
    listSort,
    refreshPinTitle,
    saveListSort,
    togglePin,
  } from "../lib/stores/ui.svelte";
  import { refreshLibrary } from "../lib/stores/library.svelte";
  import { leaveDeleted } from "../lib/stores/nav.svelte";
  import { notePlaylistChange, playlistChanges } from "../lib/stores/playlistPicker.svelte";
  import { pushToast, pushUndoToast } from "../lib/stores/toasts.svelte";
  import { listSearch } from "../lib/stores/listSearch.svelte";
  import { t } from "../lib/i18n.svelte";
  import { platform } from "../lib/platform.svelte";
  import { ui } from "../lib/stores/ui.svelte";
  import { latestRequest, pageLeft } from "../lib/requests";

  /** Easter egg (gitea#399): one empty playlist in ten announces a missing track. Drawn once
   *  per opened page. */
  const missingTrack =
    Math.random() < 0.1 || (import.meta.env.DEV && location.search.includes("egg=404"));

  const SORT_KEYS: SortKey[] = ["position", "added", "title", "artist", "album", "duration"];
  const DEFAULT_SORT = PLAYLIST_DEFAULT_SORT;
  // "Loading…" only if opening takes a while: nothing flickers on a fast page (gitea#152).
  const LOADING_DELAY_MS = 300;

  let { uuid }: { uuid: string } = $props();

  // `raw`: up to thousands of tracks, always replaced whole (#308).
  let page = $state.raw<PlaylistPage | null>(null);
  let error = $state<string | null>(null);
  let slow = $state(false);
  let query = $state("");
  let sort = $state<TrackSort>(DEFAULT_SORT);
  let editing = $state(false);
  let cleaning = $state(false);
  let moving = false;

  /** Page closed: `uuid` keeps its last value, and nothing more may come out of it (#348). */
  const left = pageLeft(() => uuid);

  /** The page opened on a playlist, until another one: back on the same playlist is another visit. */
  const visits = latestRequest();
  /** The last reading asked for: an earlier one that answers after it holds former positions (#540). */
  const loads = latestRequest();

  $effect(() => {
    const target = uuid;
    page = null;
    error = null;
    slow = false;
    query = "";
    editing = false;
    cleaning = false;
    // Remembered sort for this playlist (gitea#93); the filter starts empty.
    sort = untrack(() => listSort(target, DEFAULT_SORT));
    const timer = setTimeout(() => (slow = true), LOADING_DELAY_MS);
    open(target);
    return () => {
      clearTimeout(timer);
      visits.cancel();
      loads.cancel();
    };
  });

  // Tracks added or removed: reload in place (filter and sort kept). Not for a change made before
  // the page was opened, which reads the playlist anyway.
  let known = playlistChanges.revision;
  $effect(() => {
    const { revision } = playlistChanges;
    if (revision === known) return;
    known = revision;
    if (playlistChanges.uuid === untrack(() => uuid)) untrack(() => load(uuid));
  });

  function setSort(next: TrackSort) {
    sort = next;
    saveListSort(uuid, next).catch((e) => pushToast({ level: "error", message: String(e) }));
  }

  // Copy kept by the backend shown at once (gitea#152), then checked: it is only
  // replaced if the playlist changed since.
  async function open(target: string) {
    const ended = visits.start();
    const cached = await commands.cachedPlaylist(target).catch(() => null);
    if (ended()) return;
    if (cached && !page) page = cached;
    await load(target);
  }

  async function load(target: string) {
    const stale = loads.start();
    try {
      const fresh = await commands.playlist(
        target,
        untrack(() => page?.revision ?? null),
      );
      if (stale() || !fresh) return;
      page = fresh;
      // A playlist pinned then renamed: the sidebar picks up the new title.
      refreshPinTitle(target, fresh.playlist.title).catch(() => {});
    } catch (e) {
      if (stale()) return;
      // Kept copy already shown (offline, for example): it stays, the error goes out as a toast.
      if (page) pushToast({ level: "error", message: String(e) });
      else error = String(e);
    }
  }

  // `index`: position in the displayed list; the backend receives the original position.
  async function removeAt(index: number) {
    const entry = shown[index];
    if (!entry) return;
    // Read before the request: another playlist may be open when it ends (#401).
    const [playlist, position, id] = [uuid, entry.position - 1, entry.track.id];
    try {
      await commands.removeFromPlaylist(playlist, position, id);
      // Undoable (gitea#349): the track returns to its position, with a new date added.
      pushUndoToast(
        t.views.playlist.removed(fullTitle(entry.track)),
        () => void restore(playlist, position, id),
      );
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
    // Reloaded even on failure: a refusal means the playlist changed.
    notePlaylistChange(playlist);
  }

  // Multiple selection (gitea#332): all the displayed positions of the selected tracks;
  // undoable, each track returns to its position. More than 100 of them take several requests:
  // if one fails, what was removed before can still be undone (#402).
  async function removeSelected(ids: ReadonlySet<TrackId>) {
    const playlist = uuid;
    const items = shown
      .filter((l) => ids.has(l.track.id))
      .map((l) => ({ index: l.position - 1, trackId: l.track.id }));
    if (items.length === 0) return;
    const text = t.menu.selection;
    try {
      const result = await commands.removeManyFromPlaylist(playlist, items);
      if (result.error) pushToast({ level: "error", message: text.removedPartly(result.error) });
      const undo = {
        run: (plan: ListPlan) => commands.undoPlaylistCleanup(playlist, plan),
        changed: () => notePlaylistChange(playlist),
        done: (n: number, skipped: number) => (skipped > 0 ? text.restored(n, skipped) : null),
        stopped: text.restoredPartly,
      };
      const plan = result.undo;
      // No removal that is sure, but one whose answer was lost (#450).
      const removed = result.applied > 0 ? text.removed(result.applied) : text.removedUnsure;
      if (plan) pushUndoToast(removed, () => void undoListChanges(plan, undo));
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
    notePlaylistChange(playlist);
  }

  async function restore(playlist: string, position: number, id: number) {
    try {
      await commands.restoreToPlaylist(playlist, position, id);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
    notePlaylistChange(playlist);
  }

  // Reordering (gitea#201): only on your playlists, in the original order and without a
  // filter (the displayed positions are then those of the playlist). The displayed order changes
  // after confirmation, without rereading the playlist: right after a write, the API
  // sometimes still returns the old order.
  const reorderable = $derived(
    !!page?.playlist.mine && sort.key === "position" && !sort.descending && !query.trim(),
  );

  async function moveTrack(from: number, to: number): Promise<boolean> {
    const playlist = uuid;
    const current = page;
    const entry = current?.tracks[from];
    // One move at a time: the next one starts from the confirmed positions.
    if (!current || !entry || moving || to < 0 || to >= current.tracks.length) return false;
    moving = true;
    try {
      await commands.moveInPlaylist(playlist, from, to, entry.id);
      if (page !== current) return false;
      const tracks = [...current.tracks];
      tracks.splice(to, 0, ...tracks.splice(from, 1));
      page = { ...current, tracks };
      return true;
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
      // A refusal often means the playlist changed elsewhere: it is reread.
      notePlaylistChange(playlist);
      return false;
    } finally {
      moving = false;
    }
  }

  // `target`: the playlist edited, not always the one shown when the answer comes (#415).
  function saved(target: string, title: string, description: string) {
    if (page && !left(target))
      page = { ...page, playlist: { ...page.playlist, title, description: description || null } };
    pushToast({ level: "info", message: t.views.playlistEdit.saved });
    refreshPinTitle(target, title).catch(() => {});
    refreshLibrary("playlists");
  }

  async function deleted(target: string, title: string) {
    const pin = { kind: "playlist", uuid: target, title } as const;
    if (isPinned(pin)) await togglePin(pin).catch(() => {});
    refreshLibrary("playlists");
    if (!left(target)) leaveDeleted();
  }

  // Play / Shuffle follow the sort; a click on a track sets the whole sorted list
  // as the context, even filtered (gitea#496), and starts from that track.
  const sorted = $derived(page ? sortTracks(listTracks(page.tracks), sort) : []);
  const shown = $derived(filterTracks(sorted, query));
</script>

<section>
  {#if error}
    <p class="error">{error}</p>
  {:else if !page}
    {#if slow}<p class="muted">{t.common.loading}</p>{/if}
  {:else}
    {@const playlist = page.playlist}
    <!-- Android: header hidden during a search in the playlist (gitea#151). -->
    {#if !listSearch.active}
      <PageHeader
        image={playlist.imageUrl}
        eyebrow={t.format.playlist}
        title={playlist.title}
        description={playlist.description}
        trackIds={sorted.map((l) => l.track.id)}
        source={{ kind: "playlist", uuid: playlist.uuid, title: playlist.title }}
        queueable
        pin={{ kind: "playlist", uuid: playlist.uuid, title: playlist.title }}
        favorite={playlist.mine ? undefined : { kind: "playlist", uuid: playlist.uuid }}
        later={{ kind: "playlist", uuid: playlist.uuid }}
        onEdit={playlist.mine ? () => (editing = true) : undefined}
      >
        {#snippet meta()}
          {playlistSubtitle(playlist)}
          {#if formatLongDuration(playlist.duration)}
            · {formatLongDuration(playlist.duration)}{/if}
        {/snippet}
      </PageHeader>
    {/if}
    {#if page.tracks.length > 1}
      <TrackTools
        bind:query
        bind:sort={() => sort, setSort}
        keys={SORT_KEYS}
        count={t.common.tracksOf(shown.length, page.tracks.length)}
      />
    {/if}
    <!-- Android: no numbers, they clutter more than they help (gitea#162). -->
    {#if shown.length === 0 && query.trim()}
      <p class="muted empty">{t.library.noMatch(query.trim())}</p>
    {:else if page.tracks.length === 0}
      <p class="muted empty">
        {missingTrack && ui.settings.easterEggs ? t.eggs.track404 : t.library.empty}
      </p>
    {:else}
      <TrackList
        tracks={shown.map((l) => l.track)}
        positions={shown.map((l) => l.position)}
        context={(i) => playContext(sorted, shown, i)}
        view={viewKey(sort, query)}
        source={{ kind: "playlist", uuid: page.playlist.uuid, title: page.playlist.title }}
        numbering={platform.mobile ? "none" : "index"}
        onRemoveFromPlaylist={page.playlist.mine ? removeAt : undefined}
        onRemoveSelected={page.playlist.mine ? removeSelected : undefined}
        onMove={reorderable ? moveTrack : undefined}
      />
    {/if}
    {#if editing}
      <PlaylistEditor
        playlist={page.playlist}
        onClose={() => (editing = false)}
        onSaved={saved}
        onDeleted={deleted}
        onCleanup={() => {
          editing = false;
          cleaning = true;
        }}
      />
    {/if}
    {#if cleaning}
      {@const target = page.playlist.uuid}
      <CleanupDialog
        title={t.views.cleanup.playlistTitle}
        positions
        load={() => commands.playlistCleanup(target)}
        apply={(ops) => commands.cleanPlaylist(target, ops)}
        undo={(plan) => commands.undoPlaylistCleanup(target, plan)}
        onClose={() => (cleaning = false)}
        onChanged={() => notePlaylistChange(target)}
      />
    {/if}
  {/if}
</section>

<style>
  section {
    padding: 24px;
  }

  .muted {
    color: var(--text-muted);
  }

  .empty {
    margin: 0 10px;
  }

  .error {
    color: var(--danger);
  }
</style>
