<!-- "Customize" block of the theme in use (Settings › Themes, #527): style of the play button, the
     progress bar and the volume (#572), weight of the icons, background of "Now playing" (#530) and
     shape of its cover (#571). Kept per theme like the rest of the panel. The samples are drawings at
     their size: the real thing is in `controls.css` and `NowPlayingTrack.svelte`. -->
<script lang="ts">
  import type { ControlStyle, CoverShape, IconStyle, ThemeOptions } from "../lib/ipc";
  import { nowPlayingBackground, setThemeOptions, themeOptions, ui } from "../lib/stores/ui.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { backgroundsOf } from "../lib/nowPlayingBackground";
  import { iconFamilyOf } from "../lib/themes";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import ThemePreview from "./ThemePreview.svelte";
  import { radioKeys } from "../lib/radioKeys";

  const CONTROLS: ControlStyle[] = [
    "theme",
    "thin",
    "thick",
    "segments",
    "handle",
    "wave",
    "console",
    "dots",
  ];
  const ICONS: IconStyle[] = ["theme", "light", "regular", "bold"];
  const COVERS: CoverShape[] = ["theme", "square", "round", "vinyl"];

  const theme = $derived(ui.settings.theme);
  const options = $derived(themeOptions());
  const background = $derived(nowPlayingBackground());

  async function choose(change: Partial<ThemeOptions>) {
    try {
      await setThemeOptions(change);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
</script>

<div class="customize" role="group" aria-label={t.settings.customize}>
  <h3 class="label">{t.settings.customize}</h3>

  <p class="sub" title={t.settings.controlsHint}>{t.settings.controls}</p>
  <div class="tiles four" role="radiogroup" aria-label={t.settings.controls} {@attach radioKeys}>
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

  <p class="sub">{t.settings.coverShape}</p>
  <div class="tiles" role="radiogroup" aria-label={t.settings.coverShape} {@attach radioKeys}>
    {#each COVERS as shape (shape)}
      <button
        class="theme-card"
        class:selected={options.coverShape === shape}
        role="radio"
        aria-checked={options.coverShape === shape}
        onclick={() => choose({ coverShape: shape })}
      >
        {#if shape === "theme"}
          <ThemePreview {theme} size="tiny" />
        {:else}
          <span class="cover-sample {shape}" aria-hidden="true">
            <span class="art-tile"></span>
          </span>
        {/if}
        <span class="text">{t.settings.coverShapes[shape]}</span>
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

  .tiles {
    display: grid;
    grid-auto-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    gap: 6px;
  }

  .tiles.four {
    grid-template-columns: repeat(4, minmax(0, 1fr));
    grid-auto-flow: row;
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

  .wave .dot {
    color: var(--accent-contrast);
    background: var(--accent);
    box-shadow: none;
  }

  .wave .line {
    height: 8px;
    border-radius: 0;
    background: linear-gradient(90deg, transparent 55%, var(--rest) 55%) 0 50% / 100% 1.5px
      no-repeat;
  }

  .wave .done {
    border-radius: 0;
    -webkit-mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 8' preserveAspectRatio='none'%3E%3Cpath d='M0 4 Q3 0 6 4 T12 4' fill='none' stroke='black' stroke-width='2' stroke-linecap='round'/%3E%3C/svg%3E")
      0 50% / 12px 8px repeat-x;
    mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 8' preserveAspectRatio='none'%3E%3Cpath d='M0 4 Q3 0 6 4 T12 4' fill='none' stroke='black' stroke-width='2' stroke-linecap='round'/%3E%3C/svg%3E")
      0 50% / 12px 8px repeat-x;
  }

  .console .dot {
    border-radius: 2px;
  }

  .console .line {
    position: relative;
    height: 2px;
    border-radius: 0;
  }

  .console .line::after {
    content: "";
    position: absolute;
    top: calc(100% + 2px);
    right: 0;
    left: 0;
    height: 3px;
    background: linear-gradient(90deg, var(--rest) 1px, transparent 0) 0 0 / 5px 100%;
  }

  .console .done {
    position: relative;
    border-radius: 0;
  }

  .console .done::after {
    content: "";
    position: absolute;
    top: 50%;
    right: -3px;
    width: 6px;
    height: 10px;
    border-radius: 1px;
    background: var(--accent);
    transform: translateY(-50%);
  }

  .dots .dot {
    border: 1.5px dotted currentColor;
    box-shadow: none;
  }

  .dots .line {
    height: 5px;
    border-radius: 0;
    background: radial-gradient(circle at 2.5px 50%, var(--rest) 1.8px, transparent 2.2px) 0 0 / 7px
      100%;
  }

  .dots .done {
    border-radius: 0;
    background: radial-gradient(circle at 2.5px 50%, var(--accent) 1.8px, transparent 2.2px) 0 0 /
      7px 100%;
  }

  .cover-sample {
    display: grid;
    place-items: center;
    height: 38px;
  }

  .art-tile {
    position: relative;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    background:
      radial-gradient(circle at 30% 25%, var(--album), transparent 65%),
      linear-gradient(
        135deg,
        color-mix(in oklab, var(--album) 55%, var(--accent)),
        var(--text-muted)
      );
  }

  .cover-sample.round .art-tile {
    border-radius: 50%;
  }

  .cover-sample.vinyl .art-tile {
    border-radius: 50%;
    background: radial-gradient(
      circle,
      var(--bg) 0 9%,
      #111114 9% 12%,
      var(--album) 12% 39%,
      #111114 40% 60%,
      #222228 62% 94%,
      #111114 95% 100%
    );
    box-shadow: 0 0 0 1px color-mix(in oklab, var(--text) 24%, transparent);
  }

  :global([data-theme="studio"]) .theme-card {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .theme-card {
    border-radius: 2px;
  }
</style>
