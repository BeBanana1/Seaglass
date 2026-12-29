<!-- Cover of the current track at the bottom of the sidebar (#470), instead of the player bar's.
     `lib/sidebarCover.ts` says when. -->
<script lang="ts">
  import type { AlbumRef } from "../lib/ipc";
  import { coverLarge } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let { album, onOpenNowPlaying }: { album: AlbumRef; onOpenNowPlaying: () => void } = $props();
</script>

<div class="sidebar-cover">
  <button onclick={onOpenNowPlaying} title={t.player.openNowPlaying}>
    <img src={coverLarge(album)} alt="" />
    <span class="expand"><Icon name="add" size={16} /></span>
  </button>
</div>

<style>
  /* At the bottom, whatever the number of pins: they scroll, it keeps its size. */
  .sidebar-cover {
    flex: none;
    margin-top: auto;
    padding-top: 14px;
  }

  button {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 1;
    padding: 0;
    border-radius: min(var(--radius), 12px);
    overflow: hidden;
    background: var(--bg-raised);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.3);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.3s;
  }

  button:hover img {
    transform: scale(1.03);
  }

  .expand {
    position: absolute;
    top: 8px;
    right: 8px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    color: #fff;
    background: rgb(0 0 0 / 0.55);
    opacity: 0;
    transition: opacity var(--motion-fast);
  }

  button:hover .expand,
  button:focus-visible .expand {
    opacity: 1;
  }

  /* Square and flat, like the cover of their player bar. */
  :global(:is([data-theme="studio"], [data-theme="atelier"])) button {
    border-radius: 0;
    box-shadow: none;
  }
</style>
