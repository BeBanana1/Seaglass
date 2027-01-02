<!-- Theme gallery (Settings › Themes, gitea#390): compact thumbnails, one per family, in the mode chosen
     above them (light, dark or the device's, #513); the families that only exist in the other mode come
     after. Favorites first. The description goes in a tooltip and in `CurrentTheme`. -->
<script lang="ts">
  import { setTheme, setThemeMode, shownScheme, ui } from "../lib/stores/ui.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { modeOf, THEME_MODES } from "../lib/themeMode";
  import { familyOf, galleryOf } from "../lib/themes";
  import type { IconName } from "../lib/icons";
  import type { Theme, ThemeMode } from "../lib/ipc";
  import { platform } from "../lib/platform.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import ThemePreview from "./ThemePreview.svelte";

  const MODE_ICONS: Record<ThemeMode, IconName> = { light: "sun", dark: "moon", system: "monitor" };

  let favoritesOnly = $state(false);
  let gallery = $state<HTMLDivElement>();

  const current = $derived(ui.settings.theme);
  const mode = $derived(modeOf(ui.settings));
  const scheme = $derived(shownScheme());
  const favorites = $derived(ui.settings.favoriteThemes);
  const shown = $derived(galleryOf(scheme, favorites, favoritesOnly));
  const groups = $derived(
    [
      { id: "matching", title: t.settings.themeGroups[scheme], themes: shown.matching },
      {
        id: "others",
        title: t.settings.themeOnly[scheme === "light" ? "dark" : "light"],
        themes: shown.others,
      },
    ].filter((g) => g.themes.length > 0),
  );
  // Tab key: the thumbnail of the current theme, otherwise the first one displayed.
  const tabStop = $derived(
    groups.some((g) => g.themes.includes(current)) ? current : groups[0]?.themes[0],
  );

  async function choose(theme: Theme) {
    if (theme === current) return;
    try {
      await setTheme(theme);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  async function chooseMode(next: ThemeMode) {
    try {
      await setThemeMode(next);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  /** The card above or below, the closest on the next row: the two groups do not share their rows. */
  function neighbor(cards: HTMLElement[], from: number, down: boolean): number {
    const boxes = cards.map((c) => c.getBoundingClientRect());
    const { left, top } = boxes[from];
    const beyond = boxes.filter((b) => (down ? b.top > top + 1 : b.top < top - 1));
    if (beyond.length === 0) return from;
    const row = (down ? Math.min : Math.max)(...beyond.map((b) => b.top));
    const off = (b: DOMRect) => (Math.abs(b.top - row) > 1 ? Infinity : Math.abs(b.left - left));
    return boxes.reduce((best, b, i) => (off(b) < off(boxes[best]) ? i : best), 0);
  }

  // The arrows move the focus without applying the theme (Space or Enter does):
  // applying a theme rebuilds its decorative background, too costly on every key press.
  function onKeydown(e: KeyboardEvent) {
    const cards = [...(gallery?.querySelectorAll<HTMLButtonElement>(".theme-card") ?? [])];
    const from = cards.indexOf(document.activeElement as HTMLButtonElement);
    if (from < 0) return;
    const to: Record<string, () => number> = {
      ArrowLeft: () => Math.max(0, from - 1),
      ArrowRight: () => Math.min(cards.length - 1, from + 1),
      ArrowUp: () => neighbor(cards, from, false),
      ArrowDown: () => neighbor(cards, from, true),
      Home: () => 0,
      End: () => cards.length - 1,
    };
    if (!(e.key in to)) return;
    e.preventDefault();
    cards[to[e.key]()].focus();
  }
</script>

<div class="theme-filters">
  <div class="cache-sizes" role="radiogroup" aria-label={t.settings.themeMode}>
    {#each THEME_MODES as m (m)}
      <button
        class="cache-size"
        class:selected={mode === m}
        role="radio"
        aria-checked={mode === m}
        title={m === "system" ? t.settings.themeModeSystemHint : undefined}
        onclick={() => chooseMode(m)}
      >
        <Icon name={MODE_ICONS[m]} size={16} />
        {t.settings.themeModes[m]}
      </button>
    {/each}
  </div>
  <button
    class="theme-favorites-only"
    class:on={favoritesOnly}
    aria-pressed={favoritesOnly}
    title={t.settings.themeFavorites}
    onclick={() => (favoritesOnly = !favoritesOnly)}
  >
    <Icon name="star" size={16} filled={favoritesOnly} />
    <!-- The star alone on a phone, to stay on the line of the modes. -->
    <span class:sr-only={platform.mobile}>{t.settings.themeFavorites}</span>
  </button>
</div>

{#if groups.length === 0}
  <p class="empty">{t.settings.themeNoFavorites}</p>
{:else}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div
    role="radiogroup"
    aria-label={t.settings.themeGallery}
    bind:this={gallery}
    onkeydown={onKeydown}
  >
    {#each groups as group (group.id)}
      <div class="theme-group">
        <h2 class="group-title">{group.title} · {group.themes.length}</h2>
        <div class="themes">
          {#each group.themes as theme (familyOf(theme))}
            {@const family = familyOf(theme)}
            {@const selected = theme === current}
            <button
              class="theme-card"
              class:selected
              role="radio"
              aria-checked={selected}
              tabindex={theme === tabStop ? 0 : -1}
              title={t.settings.themes[theme].description}
              onclick={() => choose(theme)}
            >
              <ThemePreview {theme} />
              <span class="name">
                <span class="text">{t.settings.themes[family].name}</span>
                {#if favorites.includes(family)}
                  <Icon name="star" size={13} filled />
                {/if}
              </span>
            </button>
          {/each}
        </div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .theme-filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .theme-favorites-only {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--text-muted);
  }

  .theme-favorites-only:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .theme-favorites-only.on {
    color: var(--text);
    border-color: var(--accent-text);
  }

  .theme-favorites-only.on :global(svg) {
    color: var(--accent-text);
  }

  /* Not margins of the title: some themes set their own on every `h2`. */
  .theme-group {
    display: grid;
    justify-items: start;
    gap: 10px;
    margin-top: 20px;
  }

  .theme-group .themes {
    width: 100%;
  }

  .group-title {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(124px, 1fr));
    gap: 10px;
  }

  .theme-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    text-align: left;
  }

  .theme-card:hover {
    background: var(--bg-hover);
  }

  .theme-card.selected {
    border-color: var(--accent-text);
    box-shadow: 0 0 0 1px var(--accent-text);
  }

  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 2px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }

  .name :global(svg) {
    flex-shrink: 0;
    color: var(--accent-text);
  }

  .text {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .empty {
    margin: 20px 0 0;
    font-size: 13px;
    color: var(--text-muted);
  }

  /* Same selectors as the settings' (theme styles included). */
  .cache-sizes {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
  }

  .cache-size {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 14px;
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--text-muted);
  }

  .cache-size:hover:not(.selected) {
    color: var(--text);
    background: var(--bg-hover);
  }

  .cache-size.selected {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  /* Phone: modes and favorites on one line, three thumbnails per row. */
  :global(:root[data-platform="android"]) .cache-size {
    padding: 8px 10px;
  }

  :global(:root[data-platform="android"]) .theme-favorites-only {
    min-height: 42px;
    padding: 6px 12px;
  }

  :global(:root[data-platform="android"]) .themes {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  :global([data-theme="studio"]) .theme-card,
  :global([data-theme="studio"]) .theme-favorites-only {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .theme-card {
    border-radius: 2px;
  }
</style>
