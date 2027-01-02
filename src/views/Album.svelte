<script lang="ts">
  import {
    commands,
    type AlbumPage,
    type AlbumRelated,
    type AlbumSummary,
    type MediaItem,
  } from "../lib/ipc";
  import { albumKind, formatLongDuration, year } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { go } from "../lib/stores/nav.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import TrackList from "../components/TrackList.svelte";
  import AlbumCredits from "../components/AlbumCredits.svelte";
  import CardGrid from "../components/CardGrid.svelte";
  import { latestRequest } from "../lib/requests";

  /** `track`: title to highlight (pasted link, gitea#203). */
  let { id, track }: { id: number; track?: number } = $props();

  let page = $state<AlbumPage | null>(null);
  let error = $state<string | null>(null);
  /** Same album in hi-res from the artist (gitea#59), looked up after the page is shown. */
  let twin = $state<AlbumSummary | null>(null);
  /** Other versions and other albums by the artist (gitea#350), requested after the page is shown. */
  let related = $state<AlbumRelated | null>(null);

  const requests = latestRequest();
  $effect(() => {
    const target = id;
    // Another album, or the page left: nothing more is asked for this one.
    const stale = requests.start();
    page = null;
    error = null;
    twin = null;
    related = null;
    commands
      .album(target)
      .then((p) => {
        if (stale()) return;
        page = p;
        commands
          .albumRelated(target)
          .then((r) => !stale() && (related = r))
          // Optional rows: absent on error (logged on the Rust side).
          .catch((e) => {
            if (!stale()) console.warn("other versions:", e);
          });
        if (!p.album.hires) {
          commands
            .hiresTwinAlbum(target)
            .then((found) => !stale() && (twin = found))
            // Just a suggestion: an error blocks nothing, it stays in the logs.
            .catch((e) => {
              if (!stale()) console.warn("hi-res album:", e);
            });
        }
      })
      .catch((e) => {
        if (!stale()) error = String(e);
      });
    return requests.cancel;
  });

  const asItems = (albums: AlbumSummary[]): MediaItem[] =>
    albums.map((a) => ({ kind: "album", ...a }));
  // The hi-res twin already has its banner (gitea#59): not twice.
  const versions = $derived(
    related ? asItems(related.versions.filter((a) => a.id !== twin?.id)) : [],
  );
  const byArtist = $derived(related ? asItems(related.byArtist) : []);
  const mainArtist = $derived(page?.album.artists[0] ?? null);
</script>

<section>
  {#if error}
    <p class="error">{error}</p>
  {:else if !page}
    <p class="muted">{t.common.loading}</p>
  {:else}
    {@const album = page.album}
    {@const details = [
      year(album.releaseDate),
      t.common.tracks(page.tracks.length),
      formatLongDuration(page.duration),
    ].filter(Boolean)}
    <PageHeader
      image={page.coverLargeUrl ?? album.coverUrl}
      eyebrow={albumKind(album)}
      title={album.title}
      enlargeable
      trackIds={page.tracks.map((track) => track.id)}
      source={{ kind: "album", id: album.id, title: album.title }}
      queueable
      pin={{ kind: "album", id: album.id, title: album.title }}
      favorite={{ kind: "album", id: album.id }}
      later={{ kind: "album", id: album.id }}
    >
      {#snippet meta()}
        {#each album.artists as artist, i (`${i}-${artist.id}`)}
          {#if i > 0},&nbsp;{/if}{#if artist.id > 0}<button
              class="link"
              onclick={() => go({ name: "artist", id: artist.id })}
            >
              {artist.name}
            </button>{:else}<span>{artist.name}</span>{/if}
        {/each}
        <span class="details">{details.map((d) => ` · ${d}`).join("")}</span>
        {#if album.explicit}<span class="badge muted">E</span>{/if}
        {#if album.ai}<span class="badge muted">{t.common.ai}</span>{/if}
        {#if album.hires}<span class="badge">HI-RES</span>{/if}
      {/snippet}
    </PageHeader>
    {#if twin}
      {@const target = twin}
      <p class="hires-twin">
        <span class="badge">HI-RES</span>
        <span class="hires-twin-text">
          {t.views.album.hiresTwin}
          <span class="hires-twin-title">
            {target.title}{target.releaseDate ? ` (${year(target.releaseDate)})` : ""}
          </span>
        </span>
        <button class="hires-twin-open" onclick={() => go({ name: "album", id: target.id })}>
          {t.views.album.open}
        </button>
      </p>
    {/if}
    <TrackList
      tracks={page.tracks}
      source={{ kind: "album", id: page.album.id, title: page.album.title }}
      numbering="index"
      highlight={track}
      {album}
    />
    <AlbumCredits albumId={page.album.id} tracks={page.tracks} />
    {#if page.copyright}<p class="copyright">{page.copyright}</p>{/if}
    <div class="album-related">
      <CardGrid title={t.views.album.versions} items={versions} row />
      {#if mainArtist}
        {@const artist = mainArtist}
        <CardGrid
          title={t.views.album.byArtist(artist.name)}
          items={byArtist}
          row
          more={{
            label: t.views.album.seeArtist,
            onclick: () => go({ name: "artist", id: artist.id }),
          }}
        />
      {/if}
    </div>
  {/if}
</section>

<style>
  section {
    padding: 24px;
  }

  .link {
    color: var(--text);
    font-weight: 500;
  }

  .link:hover {
    text-decoration: underline;
  }

  .badge {
    margin-left: 8px;
  }

  .hires-twin {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin: 0 10px 16px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--popover-radius);
    background: var(--bg-raised);
    font-size: 13px;
  }

  .hires-twin .badge {
    margin-left: 0;
  }

  .hires-twin-text {
    flex: 1;
    font-family: var(--meta-family);
    min-width: 0;
  }

  .hires-twin-title {
    color: var(--text-muted);
  }

  .hires-twin-open {
    padding: 5px 14px;
    border-radius: 999px;
    font-weight: 600;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .hires-twin-open:hover {
    background: var(--accent-strong);
  }

  :global([data-theme="studio"]) .hires-twin,
  :global([data-theme="studio"]) .hires-twin-open,
  :global([data-theme="atelier"]) .hires-twin,
  :global([data-theme="atelier"]) .hires-twin-open {
    border-radius: 0;
  }

  .album-related {
    margin-top: 32px;
  }

  .copyright {
    margin: 20px 10px 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .muted {
    color: var(--text-muted);
  }

  .error {
    color: var(--danger);
  }
</style>
