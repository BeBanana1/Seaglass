<script lang="ts">
  // Import of a playlist from another service (gitea#328): the backend reads the playlist and looks up
  // each track on TIDAL (`importPlaylist`), the page shows the tracks found, those to
  // check (unchecked until the user keeps them), the ones not found and the ones whose search
  // failed (#292). Nothing is saved before "Create a playlist".
  import { onDestroy } from "svelte";
  import {
    commands,
    events,
    type ImportItem,
    type ImportPreview,
    type PlaySource,
    type Track,
  } from "../lib/ipc";
  import { formatLongDuration, formatTime } from "../lib/format";
  import { keptAgain } from "../lib/importKept";
  import { t } from "../lib/i18n.svelte";
  import { go } from "../lib/stores/nav.svelte";
  import { library, loadLibrary } from "../lib/stores/library.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { platform } from "../lib/platform.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import TrackList from "../components/TrackList.svelte";

  let { link }: { link: string } = $props();

  let preview = $state<ImportPreview | null>(null);
  let error = $state<string | null>(null);
  let progress = $state<{ done: number; total: number } | null>(null);
  /** Positions of the tracks to check that the user keeps. */
  let kept = $state<Set<number>>(new Set());
  /** What was ticked before a new search, ticked again if it finds the same tracks. */
  let before: { items: ImportItem[]; kept: Set<number> } | null = null;
  let creating = $state(false);
  let finished = false;
  let alive = true;

  async function load() {
    if (preview) before = { items: preview.items, kept };
    preview = null;
    error = null;
    progress = null;
    kept = new Set();
    finished = false;
    let unlisten: (() => void) | null = null;
    try {
      const fn = await events.onImportProgress((p) => {
        if (alive) progress = p;
      });
      if (!alive) {
        fn();
        return;
      }
      unlisten = fn;
      const result = await commands.importPlaylist(link);
      if (!alive) return;
      if (before) kept = keptAgain(before.items, before.kept, result.items);
      preview = result;
    } catch (e) {
      if (alive) error = String(e);
    } finally {
      finished = true;
      unlisten?.();
    }
  }

  void load();

  // Page left during the search: no point going on.
  onDestroy(() => {
    alive = false;
    if (!finished) void commands.cancelImport().catch(() => {});
  });

  const items = $derived(preview?.items ?? []);
  const found = $derived(items.filter((i) => i.sure && i.track).map((i) => i.track as Track));
  const toCheck = $derived(
    items.map((item, index) => ({ item, index })).filter(({ item }) => !item.sure && item.track),
  );
  const missing = $derived(items.filter((i) => !i.track && !i.failed));
  const failed = $derived(items.filter((i) => i.failed));
  /** Tracks kept, in the order of the original playlist. */
  const keptTracks = $derived(
    items.flatMap((item, index) =>
      item.track && (item.sure || kept.has(index)) ? [item.track] : [],
    ),
  );
  const keptIds = $derived(keptTracks.map((track) => track.id));
  const duration = $derived(keptTracks.reduce((sum, track) => sum + track.duration, 0));
  const source = $derived<PlaySource | undefined>(
    preview ? { kind: "import", link, title: preview.name } : undefined,
  );

  function toggle(index: number) {
    const next = new Set(kept);
    if (next.has(index)) next.delete(index);
    else next.add(index);
    kept = next;
  }

  async function create() {
    if (!preview || creating || keptIds.length === 0) return;
    creating = true;
    try {
      const uuid = await commands.createPlaylist(preview.name, keptIds);
      if (!alive) return;
      pushToast({ level: "info", message: t.views.import.created(preview.name) });
      go({ name: "playlist", uuid });
    } catch (e) {
      if (alive) pushToast({ level: "error", message: String(e) });
    } finally {
      // Even after a failure: the playlist may exist, without all its tracks (#294).
      if (library.playlists.items) loadLibrary("playlists", true);
      if (alive) creating = false;
    }
  }

  const artists = (track: Track) => track.artists.map((a) => a.name).join(", ");
</script>

{#snippet names(list: ImportItem[])}
  <ul class="import-missing">
    {#each list as item, i (i)}
      <li>
        <span class="title">{item.title}</span>
        {#if item.artist}<span class="sub">· {item.artist}</span>{/if}
      </li>
    {/each}
  </ul>
{/snippet}

<section class="import">
  {#if error}
    <p class="error">{error}</p>
    <button class="import-retry" onclick={() => void load()}>{t.views.import.retry}</button>
  {:else if !preview}
    <div class="import-loading">
      <p class="muted">
        {progress ? t.views.import.matching(progress.done, progress.total) : t.views.import.reading}
      </p>
      <progress class="import-progress" max={progress?.total || 1} value={progress?.done ?? 0}
      ></progress>
    </div>
  {:else}
    <PageHeader
      image={keptTracks[0]?.album.coverLargeUrl ?? keptTracks[0]?.album.coverUrl ?? null}
      eyebrow={t.views.import.eyebrow}
      title={preview.name}
      description={t.views.import.from(t.views.import.services[preview.service])}
      trackIds={keptIds}
      {source}
      queueable
    >
      {#snippet meta()}
        {t.views.import.kept(keptIds.length)}
        {#if formatLongDuration(duration)}
          · {formatLongDuration(duration)}{/if}
      {/snippet}
    </PageHeader>

    <div class="import-actions">
      <button class="import-create" onclick={create} disabled={creating || keptIds.length === 0}>
        {creating ? t.views.import.creating : t.views.import.create}
      </button>
      {#if preview.read < preview.total}
        <p class="import-partial">{t.views.import.partial(preview.read, preview.total)}</p>
      {/if}
    </div>

    {#if keptIds.length === 0 && toCheck.length === 0}
      <p class="muted">{t.views.import.nothingKept}</p>
    {/if}

    {#if found.length > 0}
      <h2>{t.views.import.found} <span class="count">{found.length}</span></h2>
      <TrackList tracks={found} {source} numbering={platform.mobile ? "none" : "index"} />
    {/if}

    {#if toCheck.length > 0}
      <h2>{t.views.import.toCheck} <span class="count">{toCheck.length}</span></h2>
      <p class="muted hint">{t.views.import.toCheckHint}</p>
      <ul class="import-check">
        {#each toCheck as { item, index } (index)}
          {@const track = item.track as Track}
          <li>
            <label class="import-check-row" class:kept={kept.has(index)}>
              <input type="checkbox" checked={kept.has(index)} onchange={() => toggle(index)} />
              {#if track.album.coverSmallUrl ?? track.album.coverUrl}
                <img
                  decoding="async"
                  loading="lazy"
                  src={track.album.coverSmallUrl ?? track.album.coverUrl}
                  alt=""
                />
              {/if}
              <span class="import-candidate">
                <span class="title">{track.title}{track.version ? ` (${track.version})` : ""}</span>
                <span class="sub">
                  {artists(track)} · {track.album.title} · {formatTime(track.duration)}
                </span>
                <span class="sub original">
                  {t.views.import.originally} : {item.title}{item.artist ? ` · ${item.artist}` : ""}
                </span>
              </span>
            </label>
          </li>
        {/each}
      </ul>
    {/if}

    {#if failed.length > 0}
      <h2>{t.views.import.failed} <span class="count">{failed.length}</span></h2>
      <p class="muted hint">{t.views.import.failedHint}</p>
      {@render names(failed)}
      <button class="import-retry" onclick={() => void load()}>{t.views.import.retry}</button>
    {/if}

    {#if missing.length > 0}
      <h2>{t.views.import.missing} <span class="count">{missing.length}</span></h2>
      {@render names(missing)}
    {/if}
  {/if}
</section>

<style>
  section {
    padding: 24px;
  }

  h2 {
    margin: 28px 0 10px;
    font-size: 1.1rem;
  }

  .count {
    margin-left: 6px;
    font-weight: 400;
    color: var(--text-muted);
  }

  .muted {
    color: var(--text-muted);
  }

  .hint {
    margin: -4px 0 10px;
    font-size: 0.85rem;
  }

  .error {
    color: var(--danger);
  }

  .import-loading {
    max-width: 420px;
    margin: 48px auto;
    text-align: center;
  }

  .import-progress {
    width: 100%;
    accent-color: var(--accent);
  }

  .import-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 16px;
    margin: -4px 0 8px;
  }

  .import-create {
    padding: 8px 18px;
    border: none;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-contrast);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .import-create:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .import-partial {
    margin: 0;
    font-size: 0.85rem;
    color: var(--warn);
  }

  .import-retry {
    margin-top: 8px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .import-check-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px;
    border-radius: 8px;
    cursor: pointer;
    opacity: 0.75;
  }

  .import-check-row.kept {
    opacity: 1;
  }

  .import-check-row:hover {
    background: var(--bg-hover);
  }

  .import-check-row img {
    width: 40px;
    height: 40px;
    border-radius: 4px;
    object-fit: cover;
  }

  .import-candidate {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .original {
    font-style: italic;
  }

  .import-missing li {
    padding: 6px 8px;
  }
</style>
