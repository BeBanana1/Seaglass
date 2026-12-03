<script lang="ts">
  // TIDAL Rewind card of the home's Shortcuts row (#129): opens the user's Rewind in the
  // browser. The address stays in the backend (`open_rewind`).
  import { openRewind } from "../lib/rewind";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let { title }: { title: string } = $props();
</script>

<button class="card rewind-card" onclick={openRewind} title={t.views.home.rewindHint}>
  <div class="image">
    <span class="rewind-art" aria-hidden="true">
      <span class="rewind-word">{title}</span>
      <Icon name="external" size={22} />
    </span>
  </div>
  <span class="title">{title}</span>
  <span class="sub">{t.views.home.rewindSub}</span>
</button>

<style>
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
    aspect-ratio: 1;
    margin-bottom: 6px;
    border-radius: var(--radius-card);
    overflow: hidden;
    background: var(--bg-raised);
    box-shadow: var(--shadow-cover, none);
  }

  .rewind-art {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: flex-start;
    width: 100%;
    height: 100%;
    padding: 14px;
    color: var(--accent-contrast);
    background: linear-gradient(
      135deg,
      var(--accent),
      color-mix(in srgb, var(--accent) 45%, var(--bg-raised))
    );
  }

  .rewind-word {
    font-size: 22px;
    font-weight: 800;
    line-height: 1.1;
    overflow-wrap: anywhere;
  }

  .rewind-art :global(svg) {
    align-self: flex-end;
  }

  .title,
  .sub {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }

  .title {
    font-weight: 500;
  }

  .sub {
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
