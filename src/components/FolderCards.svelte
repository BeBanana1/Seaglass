<script lang="ts">
  // Playlist folder cards (gitea#331), at the top of Library › Playlists. Nothing is
  // rendered without a folder. Same grid and classes as the cards (`.card`): the themes
  // style them the same; `.folder-card` in addition.
  import type { PlaylistFolder, PlaylistSummary } from "../lib/ipc";
  import { folderPlaylists } from "../lib/stores/folders.svelte";
  import { go } from "../lib/stores/nav.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let { items, playlists }: { items: PlaylistFolder[]; playlists: PlaylistSummary[] } = $props();

  /** Only the covers shown: a hidden image is still a node to build (#544). */
  function mosaicOf(inside: PlaylistSummary[]): PlaylistSummary[] {
    const covers = inside.filter((p) => p.imageUrl);
    return covers.slice(0, covers.length < 4 ? 1 : 4);
  }
</script>

{#if items.length > 0}
  <div class="items">
    {#each items as folder (folder.id)}
      {@const inside = folderPlaylists(folder, playlists)}
      {@const covers = mosaicOf(inside)}
      <button class="card folder-card" onclick={() => go({ name: "folder", id: folder.id })}>
        <div class="image">
          <!-- Four covers of the folder as a mosaic, a single one below that, otherwise the icon. -->
          {#if covers.length > 0}
            <div class="mosaic" class:single={covers.length === 1}>
              {#each covers as p (p.uuid)}
                <img decoding="async" src={p.imageUrl} alt="" loading="lazy" />
              {/each}
            </div>
          {/if}
          <span class="badge-icon">
            <Icon name="folder" size={covers.length > 0 ? 20 : 48} />
          </span>
        </div>
        <span class="title">{folder.name}</span>
        <span class="sub">{t.library.folders.count(inside.length)}</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .items {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    margin-bottom: 8px;
  }

  :global(:root[data-platform="android"]) .items {
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    padding: 10px;
    border-radius: var(--radius);
    text-align: left;
  }

  .card:hover {
    background: var(--bg-hover);
  }

  .image {
    position: relative;
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    margin-bottom: 6px;
    border-radius: var(--radius-card);
    overflow: hidden;
    color: var(--text-muted);
    background: var(--bg-raised);
    box-shadow: var(--shadow-cover, none);
  }

  .mosaic {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
  }

  .mosaic.single {
    grid-template-columns: 1fr;
  }

  .mosaic img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  /* With covers: small badge at the bottom left, to tell a folder
     from a playlist. */
  .mosaic + .badge-icon {
    position: absolute;
    left: 8px;
    bottom: 8px;
    display: grid;
    place-items: center;
    padding: 5px;
    border-radius: 6px;
    color: var(--text);
    background: color-mix(in srgb, var(--bg) 80%, transparent);
  }

  .title,
  .sub {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: 500;
  }

  .sub {
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
