<!-- Current theme (Settings › Themes, gitea#390): thumbnail, description, favorite, and what the theme
     keeps for itself (#513): accent color, controls and icons (#527), and on desktop the signal path, the
     next track and the cover. "Reset this theme" (#569) covers all of it but the accent color.
     `side`: column beside the gallery; otherwise above it. `low`: little height, smaller thumbnail. -->
<script lang="ts">
  import {
    applyOptionsToAll,
    resetThemeOptions,
    setThemeOptions,
    themeOptions,
    themeOptionsUntouched,
    toggleFavoriteTheme,
    ui,
  } from "../lib/stores/ui.svelte";
  import { pushToast, pushUndoToast } from "../lib/stores/toasts.svelte";
  import { BAR_SIGNAL_PATHS } from "../lib/barSignalPath";
  import { platform } from "../lib/platform.svelte";
  import { familyOf } from "../lib/themes";
  import { t } from "../lib/i18n.svelte";
  import AccentPicker from "./AccentPicker.svelte";
  import Icon from "./Icon.svelte";
  import ThemeCustomize from "./ThemeCustomize.svelte";
  import ThemePreview from "./ThemePreview.svelte";
  import RadioGroup from "./RadioGroup.svelte";
  import Switch from "./Switch.svelte";

  let { side = false, low = false }: { side?: boolean; low?: boolean } = $props();

  const current = $derived(ui.settings.theme);
  const family = $derived(familyOf(current));
  const options = $derived(themeOptions());
  const untouched = $derived(themeOptionsUntouched());
  const favorite = $derived(ui.settings.favoriteThemes.includes(family));
  const favoriteLabel = $derived(
    favorite ? t.settings.themeFavoriteRemove : t.settings.themeFavoriteAdd,
  );
  const SWITCHES = [
    { key: "showNextTrack", label: "nextTrack", hint: "nextTrackHint" },
    { key: "sidebarCover", label: "sidebarCover", hint: "sidebarCoverHint" },
  ] as const;

  async function run(action: () => Promise<void>) {
    try {
      await action();
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  const applyToAll = () =>
    run(async () => {
      const undo = await applyOptionsToAll();
      pushUndoToast(t.settings.themeAppliedToAll, () => void run(undo));
    });

  const reset = () =>
    run(async () => {
      const undo = await resetThemeOptions();
      pushUndoToast(t.settings.themeResetDone, () => void run(undo));
    });
</script>

<section class="theme-current" class:side aria-label={t.settings.themeCurrent}>
  <ThemePreview theme={current} size={platform.mobile || low ? "small" : "large"} />
  <div class="about">
    <div class="title">
      <h2 class="name">{t.settings.themes[family].name}</h2>
      <button
        class="theme-favorite"
        class:on={favorite}
        aria-pressed={favorite}
        aria-label={favoriteLabel}
        title={favoriteLabel}
        onclick={() => run(() => toggleFavoriteTheme(family))}
      >
        <Icon name="star" size={20} filled={favorite} />
      </button>
    </div>
    <p class="desc">{t.settings.themes[current].description}</p>
  </div>

  <div class="own">
    <div class="option">
      <h3 class="label" title={t.settings.accentHint}>{t.settings.accent}</h3>
      <AccentPicker />
    </div>
    <ThemeCustomize />
    <!-- No player bar nor sidebar of this kind on a phone. -->
    {#if !platform.mobile}
      <div class="option">
        <h3 class="label">{t.settings.barSignalPath}</h3>
        <RadioGroup
          options={BAR_SIGNAL_PATHS}
          value={options.barSignalPath}
          label={t.settings.barSignalPath}
          look="words"
          tight
          wrap
          text={(choice) => t.settings.barSignalPaths[choice]}
          hint={(choice) => t.settings.barSignalPathHints[choice]}
          onchange={(choice) => run(() => setThemeOptions({ barSignalPath: choice }))}
        />
      </div>
      <div class="option switches">
        {#each SWITCHES as { key, label, hint } (key)}
          <label class="switch-row" title={t.settings[hint]}>
            <span>{t.settings[label]}</span>
            <Switch
              on={options[key]}
              label={t.settings[label]}
              onclick={() => run(() => setThemeOptions({ [key]: !options[key] }))}
            />
          </label>
        {/each}
      </div>
    {/if}
    <div class="actions">
      <button
        class="theme-apply-all"
        title={platform.mobile ? t.settings.themeApplyAllHintMobile : t.settings.themeApplyAllHint}
        onclick={applyToAll}
      >
        {t.settings.themeApplyAll}
      </button>
      <!-- Not `disabled`, which would drop the keyboard focus right after the press. -->
      <button
        class="theme-reset"
        aria-disabled={untouched}
        title={platform.mobile ? t.settings.themeResetHintMobile : t.settings.themeResetHint}
        onclick={() => {
          if (!untouched) void reset();
        }}
      >
        {t.settings.themeReset}
      </button>
    </div>
  </div>
</section>

<style>
  .theme-current {
    display: grid;
    grid-template-columns: clamp(100px, 36%, 220px) minmax(0, 1fr);
    gap: 14px 16px;
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .theme-current.side {
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }

  .about {
    min-width: 0;
  }

  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .name {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
  }

  .theme-favorite {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 34px;
    height: 34px;
    border-radius: var(--radius-pill);
    color: var(--text-muted);
  }

  .theme-favorite:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .theme-favorite.on {
    color: var(--accent-text);
  }

  .desc {
    margin: 2px 0 0;
    font-size: 13px;
    color: var(--text-muted);
  }

  .own {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 14px 32px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }

  .side .own {
    flex-direction: column;
    flex-wrap: nowrap;
    align-items: stretch;
  }

  .option {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .label {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }

  .switches {
    align-items: stretch;
    gap: 10px;
  }

  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    font-size: 13px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .side .actions > button {
    flex: 1 1 auto;
  }

  .theme-apply-all,
  .theme-reset {
    min-height: 34px;
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--text);
  }

  .theme-apply-all:hover,
  .theme-reset:hover:not([aria-disabled="true"]) {
    background: var(--bg-hover);
  }

  .theme-reset[aria-disabled="true"] {
    opacity: 0.45;
    cursor: default;
  }

  :global([data-theme="studio"]) .theme-current,
  :global([data-theme="studio"]) .theme-apply-all,
  :global([data-theme="studio"]) .theme-reset {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .theme-current {
    border-radius: 2px;
  }
</style>
