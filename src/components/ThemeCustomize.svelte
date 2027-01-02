<!-- "Customize" block of the theme in use (Settings › Themes, #527): style of the play button, the
     progress bar and the volume, weight of the icons, and background of "Now playing" (#530). Kept per theme like the rest of the panel. The
     samples are drawings at their size: the real thing is in `controls.css`. -->
<script lang="ts">
  import type { ControlStyle, IconStyle, ThemeOptions } from "../lib/ipc";
  import { nowPlayingBackground, setThemeOptions, themeOptions, ui } from "../lib/stores/ui.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { backgroundsOf } from "../lib/nowPlayingBackground";
  import { iconFamilyOf } from "../lib/themes";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import ThemePreview from "./ThemePreview.svelte";
  import { radioKeys } from "../lib/radioKeys";

  const CONTROLS: ControlStyle[] = ["theme", "thin", "thick", "segments", "handle"];
  const ICONS: IconStyle[] = ["theme", "light", "regular", "bold"];

  const theme = $derived(ui.settings.theme);
  const options = $derived(themeOptions());
  const background = $derived(nowPlayingBackground());
  const untouched = $derived(
    options.controls === "theme" && options.icons === "theme" && background === "theme",
  );

  async function choose(change: Partial<ThemeOptions>) {
    try {
      await setThemeOptions(change);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
</script>

<div class="customize" role="group" aria-label={t.settings.customize}>
  <div class="head">
    <h3 class="label">{t.settings.customize}</h3>
    <!-- Not `disabled`, which would drop the keyboard focus right after the press. -->
    <button
      class="customize-reset"
      aria-disabled={untouched}
      title={t.settings.customizeResetHint}
      onclick={() => {
        if (untouched) return;
        void choose({ controls: "theme", icons: "theme", nowPlayingBackground: "theme" });
      }}
    >
      {t.settings.customizeReset}
    </button>
  </div>

  <p class="sub" title={t.settings.controlsHint}>{t.settings.controls}</p>
  <div class="tiles" role="radiogroup" aria-label={t.settings.controls} {@attach radioKeys}>
    {#each CONTROLS as style (style)}
      <button
        class="theme-card"
        class:selected={options.controls === style}
        role="radio"
        aria-checked={options.controls === style}
        onclick={() => choose({ controls: style })}
      >
        {#if style === "theme"}
          <ThemePreview {theme} size="tiny" />
        {:else}
          <span class="sample {style}" aria-hidden="true">
            <span class="dot"><Icon name="play" size={10} filled /></span>
            <span class="line"><span class="done"></span></span>
          </span>
        {/if}
        <span class="text">{t.settings.controlStyles[style]}</span>
      </button>
    {/each}
  </div>

  <p class="sub">{t.settings.icons}</p>
  <div class="tiles" role="radiogroup" aria-label={t.settings.icons} {@attach radioKeys}>
    {#each ICONS as style (style)}
      {@const family = style === "theme" ? iconFamilyOf(theme) : style}
      <button
        class="theme-card"
        class:selected={options.icons === style}
        role="radio"
        aria-checked={options.icons === style}
        onclick={() => choose({ icons: style })}
      >
        <span class="icons" aria-hidden="true">
          <Icon name="home" {family} />
          <Icon name="heart" {family} />
        </span>
        <span class="text">{t.settings.iconStyles[style]}</span>
      </button>
    {/each}
  </div>

  <p class="sub">{t.settings.npBackground}</p>
  <div class="tiles" role="radiogroup" aria-label={t.settings.npBackground} {@attach radioKeys}>
    {#each backgroundsOf(theme) as choice (choice)}
      <button
        class="theme-card"
        class:selected={background === choice}
        role="radio"
        aria-checked={background === choice}
        onclick={() => choose({ nowPlayingBackground: choice })}
      >
        {#if choice === "theme"}
          <ThemePreview {theme} size="tiny" />
        {:else}
          <span class="background {choice}" aria-hidden="true"></span>
        {/if}
        <span class="text">{t.settings.npBackgrounds[choice]}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .customize {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    max-width: 380px;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .label {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }

  .sub {
    margin: 2px 0 0;
    font-size: 13px;
    color: var(--text-muted);
  }

  .customize-reset {
    min-height: 28px;
    padding: 3px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 12px;
    color: var(--text);
  }

  .customize-reset:hover:not([aria-disabled="true"]) {
    background: var(--bg-hover);
  }

  .customize-reset[aria-disabled="true"] {
    opacity: 0.45;
    cursor: default;
  }

  .tiles {
    display: grid;
    grid-auto-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    gap: 6px;
  }

  /* Same class as the cards of the gallery: each theme marks the chosen one its own way. */
  .theme-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 4px 4px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .theme-card:hover {
    background: var(--bg-hover);
  }

  .theme-card.selected {
    border-color: var(--accent-text);
    box-shadow: 0 0 0 1px var(--accent-text);
  }

  /* The column of the panel leaves about 50 px to a tile: its words may use the padding. */
  .text {
    margin: 0 -2px;
    overflow: hidden;
    font-size: 11px;
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }

  .icons {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 28px;
    color: var(--text);
  }

  .background {
    height: 38px;
    border: 1px solid var(--border);
    border-radius: calc(var(--radius) / 2);
    background: var(--bg);
  }

  .background.cover {
    background:
      radial-gradient(circle at 25% 20%, var(--album), transparent 65%),
      radial-gradient(
        circle at 85% 90%,
        color-mix(in oklab, var(--album) 60%, var(--accent)),
        transparent 60%
      ),
      var(--bg);
  }

  .sample {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 38px;
    padding: 0 4px;
    color: var(--text);
  }

  .dot {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px currentColor;
  }

  .line {
    --rest: color-mix(in oklab, var(--text) 25%, transparent);
    display: flex;
    align-items: center;
    width: 100%;
    height: 3px;
    border-radius: 999px;
    background: var(--rest);
  }

  .done {
    width: 55%;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }

  .thin .dot {
    box-shadow: inset 0 0 0 1px currentColor;
  }

  .thin .line {
    height: 1px;
  }

  .thin .done {
    background: var(--text);
  }

  .thick .dot {
    color: var(--accent-contrast);
    background: var(--accent);
    box-shadow: none;
  }

  .thick .line {
    height: 7px;
  }

  .segments .dot {
    border-radius: 0;
    box-shadow: inset 0 0 0 1.5px var(--accent-text);
  }

  .segments .line {
    height: 7px;
    border-radius: 0;
    background: linear-gradient(90deg, var(--rest) 3px, transparent 0) 0 0 / 5px 100%;
  }

  .segments .done {
    background: linear-gradient(90deg, var(--accent) 3px, transparent 0) 0 0 / 5px 100%;
  }

  .handle .done {
    position: relative;
  }

  .handle .done::after {
    content: "";
    position: absolute;
    top: 50%;
    right: -5px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--accent);
    transform: translateY(-50%);
  }

  :global([data-theme="studio"]) .theme-card,
  :global([data-theme="studio"]) .customize-reset {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .theme-card {
    border-radius: 2px;
  }
</style>
