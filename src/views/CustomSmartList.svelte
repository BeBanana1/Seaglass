<script lang="ts">
  // User-defined smart playlist (#153): computed by `custom_smart_list_tracks`, editable
  // via `SmartListEditor`, pinnable, playable in blind test, and exportable to a playlist.
  import { onDestroy } from "svelte";
  import { commands, type CustomSmartList, type PlaySource, type Track } from "../lib/ipc";
  import { formatLongDuration } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { summarizeSmartList } from "../lib/smartRules";
  import { isPinned, refreshCustomSmartPinTitle, togglePin } from "../lib/stores/ui.svelte";
  import { leaveDeleted } from "../lib/stores/nav.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { platform } from "../lib/platform.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import TrackList from "../components/TrackList.svelte";
  import SmartListEditor from "../components/SmartListEditor.svelte";

  let { id }: { id: string } = $props();

  let list = $state<CustomSmartList | null>(null);
  let tracks = $state.raw<Track[] | null>(null);
  let notFound = $state(false);
  let error = $state<string | null>(null);
  let editing = $state(false);
  let reloadVersion = $state(0);

  /** The page shows another list, or is closed: an answer about `target` no longer concerns it
   *  (#415). */
  let closed = false;
  onDestroy(() => (closed = true));
  const left = (target: string) => closed || target !== id;

  $effect(() => {
    void id;
    editing = false;
  });

  $effect(() => {
    const asked = id;
    void reloadVersion;
    let stale = false;
    list = null;
    tracks = null;
    notFound = false;
    error = null;
    commands
      .customSmartList(asked)
      .then((found) => {
        if (stale) return;
        if (!found) {
          notFound = true;
          return;
        }
        list = found;
        refreshCustomSmartPinTitle(found.id, found.name).catch(() => {});
        return commands.customSmartListTracks(asked).then((loaded) => {
          if (!stale) tracks = loaded;
        });
      })
      .catch((e) => {
        if (!stale) error = String(e);
      });
    return () => (stale = true);
  });

  const source = $derived<PlaySource | undefined>(
    list ? { kind: "customSmart", id: list.id, title: list.name } : undefined,
  );
  const duration = $derived((tracks ?? []).reduce((sum, track) => sum + track.duration, 0));

  function onSaved(updated: CustomSmartList) {
    if (!left(updated.id)) {
      list = updated;
      reloadVersion++;
    }
    refreshCustomSmartPinTitle(updated.id, updated.name).catch(() => {});
    pushToast({ level: "info", message: t.views.smart.editor.saved });
  }

  async function onDeleted(target: string, title: string) {
    const pin = { kind: "customSmart", id: target, title } as const;
    if (isPinned(pin)) await togglePin(pin).catch(() => {});
    pushToast({ level: "info", message: t.views.smart.editor.deleted(title) });
    if (!left(target)) leaveDeleted();
  }
</script>

<section class="smart-list">
  {#if error}
    <p class="error">{error}</p>
  {:else if notFound}
    <p class="muted">{t.views.smart.notFound}</p>
  {:else if !list}
    <p class="muted">{t.common.loading}</p>
  {:else}
    <PageHeader
      image={tracks?.[0]?.album.coverLargeUrl ?? tracks?.[0]?.album.coverUrl ?? null}
      eyebrow={t.views.smart.eyebrow}
      title={list.name}
      description={summarizeSmartList(list)}
      trackIds={(tracks ?? []).map((track) => track.id)}
      {source}
      pin={{ kind: "customSmart", id: list.id, title: list.name }}
      queueable
      onEdit={() => (editing = true)}
    >
      {#snippet meta()}
        {#if tracks}
          {t.common.tracks(tracks.length)}
          {#if formatLongDuration(duration)}
            · {formatLongDuration(duration)}{/if}
        {/if}
      {/snippet}
    </PageHeader>
    <p class="smart-scope">{t.views.smart.customScope}</p>
    {#if !tracks}
      <p class="muted">{t.common.loading}</p>
    {:else if tracks.length === 0}
      <p class="muted">{t.views.smart.customEmpty}</p>
    {:else}
      <TrackList {tracks} {source} numbering={platform.mobile ? "none" : "index"} />
    {/if}
    {#if editing}
      <SmartListEditor {list} onClose={() => (editing = false)} {onSaved} {onDeleted} />
    {/if}
  {/if}
</section>

<style>
  section {
    padding: 24px;
  }

  .smart-scope {
    margin: -8px 0 16px;
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .muted {
    color: var(--text-muted);
  }

  .error {
    color: var(--danger);
  }
</style>
