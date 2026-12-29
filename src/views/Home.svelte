<script lang="ts">
  import { onMount } from "svelte";
  import type { HomeSection } from "../lib/ipc";
  import {
    home,
    loadHome,
    refreshPlayHistory,
    reloadHome,
    skipFeatured,
    visitPlayHistory,
  } from "../lib/stores/home.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { watchHistory } from "../lib/stores/handoff.svelte";
  import { resetHomeLayout, saveHomeLayout, setHomeFeatured, ui } from "../lib/stores/ui.svelte";
  import CardGrid from "../components/CardGrid.svelte";
  import Hero from "../components/Hero.svelte";
  import HomeEditor from "../components/HomeEditor.svelte";
  import RewindCard from "../components/RewindCard.svelte";
  import { isYearlyMix } from "../lib/rewind";
  import { t } from "../lib/i18n.svelte";

  // `resuming`: the app opened before its session was restored (#310), and already says so when
  // TIDAL cannot be reached.
  let { resuming = false }: { resuming?: boolean } = $props();

  let editing = $state(false);

  const customized = $derived(
    ui.settings.home.order.length > 0 ||
      ui.settings.home.hidden.length > 0 ||
      ui.settings.home.featuredHidden,
  );

  // Plays received from the linked device (gitea#430): the sync at launch is enough here.
  onMount(() => watchHistory(refreshPlayHistory, false));

  onMount(async () => {
    visitPlayHistory();
    const error = await loadHome();
    // Without a page to show, the error takes its place.
    if (error && home.rows && !resuming) pushToast({ level: "error", message: error });
  });

  /** Shows the new layout right away, then saves it (rolls back on failure). */
  async function change(next: HomeSection[]) {
    const previous = home.rows;
    home.rows = next;
    const shown = home.rows;
    try {
      await saveHomeLayout(next);
    } catch (e) {
      // Changed or read again since: that is not to be undone.
      if (home.rows === shown) home.rows = previous;
      pushToast({ level: "error", message: String(e) });
    }
  }

  async function toggleFeatured(shown: boolean) {
    try {
      await setHomeFeatured(shown);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  async function reset() {
    try {
      await resetHomeLayout();
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
      return;
    }
    // Only the backend knows the order of the feed: reload the home page.
    const error = await reloadHome();
    if (error) pushToast({ level: "error", message: error });
  }
</script>

<section>
  <div class="home-head">
    <h1>{t.views.home.title}</h1>
    {#if home.rows}
      <button
        class="home-customize"
        class:active={editing}
        aria-expanded={editing}
        onclick={() => (editing = !editing)}
      >
        {editing ? t.views.home.done : t.views.home.customize}
      </button>
    {/if}
  </div>
  {#if home.error}
    <p class="error">{home.error}</p>
  {:else if !home.rows}
    <p class="muted">{t.common.loading}</p>
  {:else if editing}
    <HomeEditor
      sections={home.rows}
      canReset={customized}
      featuredHidden={ui.settings.home.featuredHidden}
      onchange={change}
      onfeatured={toggleFeatured}
      onreset={reset}
    />
  {:else}
    {#if home.featured}
      <Hero
        album={home.featured.album}
        context={home.featured.context}
        onskip={home.candidates.length > 1 ? skipFeatured : undefined}
      />
    {/if}
    {#each home.visible as row, i (`${row.key}-${i}`)}
      {#if row.rewind}
        {@const rewindTitle = row.rewind}
        <!-- TIDAL Rewind (#129): the card follows the year's mix, put first by the backend. -->
        <CardGrid
          title={row.title}
          items={row.items}
          row
          insert={{ at: isYearlyMix(row.items[0]) ? 1 : 0, card: rewindCard }}
        />
        {#snippet rewindCard()}<RewindCard title={rewindTitle} />{/snippet}
      {:else}
        <CardGrid title={row.title} items={row.items} row />
      {/if}
    {/each}
    {#if home.rows.length > 0 && home.visible.length === 0}
      <p class="muted">{t.views.home.allHidden}</p>
    {/if}
  {/if}
</section>

<style>
  section {
    padding: 24px;
  }

  .home-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin: 0 10px 20px;
  }

  h1 {
    margin: 0;
    font-size: 26px;
  }

  .home-customize {
    flex-shrink: 0;
    padding: 6px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 600;
    letter-spacing: var(--label-tracking);
    text-transform: var(--label-transform);
    color: var(--text-muted);
    background: var(--control-bg, none);
    box-shadow: var(--shadow-raised);
  }

  .home-customize:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .home-customize.active {
    border-color: transparent;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .home-customize.active:hover {
    background: var(--accent-strong);
  }

  .muted {
    margin: 0 10px;
    color: var(--text-muted);
  }

  .error {
    margin: 0 10px;
    color: var(--danger);
  }

  :global([data-theme="studio"]) .home-customize {
    font-size: 12px;
  }
</style>
