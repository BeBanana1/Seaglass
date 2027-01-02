<!-- Accent color (Settings › Themes): the theme's own, a free color or a suggested one, bright on a dark
     theme and deep on a light one (#513). Kept for the current theme only (gitea#250), its light and
     dark variants apart. -->
<script lang="ts">
  import { ACCENT_PRESETS } from "../lib/accent";
  import { currentAccent, setAccent, ui } from "../lib/stores/ui.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { themeInfo } from "../lib/themes";
  import { t } from "../lib/i18n.svelte";
  import { radioKeys } from "../lib/radioKeys";

  const current = $derived(currentAccent());
  const presets = $derived(ACCENT_PRESETS[themeInfo(ui.settings.theme).scheme]);
  // A color of the other set, chosen before there were two, is a free one: it stays.
  const custom = $derived(current !== null && !presets.includes(current));

  async function choose(accent: string | null) {
    if (accent === current) return;
    try {
      await setAccent(accent);
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  // `change` (not `input`): a single write when the picker closes.
  function onPick(e: Event) {
    choose((e.currentTarget as HTMLInputElement).value.toLowerCase());
  }
</script>

<div class="accents" role="radiogroup" aria-label={t.settings.accent} {@attach radioKeys}>
  <button
    class="accent-theme"
    class:selected={current === null}
    role="radio"
    aria-checked={current === null}
    onclick={() => choose(null)}
  >
    {t.settings.accentTheme}
  </button>
  <label class="accent-custom" class:selected={custom} title={t.settings.accentOther}>
    <input
      type="color"
      value={current ?? presets[0]}
      onchange={onPick}
      aria-label={t.settings.accentOther}
    />
    <span>{custom ? current : t.settings.accentOtherShort}</span>
  </label>
  <!-- On a line of their own, the eight together. -->
  <span class="break"></span>
  {#each presets as color, i (color)}
    <button
      class="accent-swatch"
      class:selected={current === color}
      style:--swatch={color}
      role="radio"
      aria-checked={current === color}
      aria-label={t.settings.accentNames[i] ?? color}
      title={t.settings.accentNames[i] ?? color}
      onclick={() => choose(color)}
    ></button>
  {/each}
</div>

<style>
  .accents {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    /* Twice between the two lines: the break is one too. */
    gap: 5px 6px;
  }

  .break {
    flex-basis: 100%;
  }

  .accent-theme,
  .accent-custom {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 13px;
    color: var(--text-muted);
    cursor: pointer;
  }

  .accent-theme:hover,
  .accent-custom:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .accent-theme.selected,
  .accent-custom.selected {
    color: var(--text);
    border-color: var(--accent-text);
  }

  .accent-swatch {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--swatch);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.25) inset;
  }

  .accent-swatch.selected {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }

  .accent-custom {
    padding-left: 6px;
  }

  .accent-custom input {
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: none;
    cursor: pointer;
  }

  .accent-custom input::-webkit-color-swatch-wrapper {
    padding: 0;
  }

  .accent-custom input::-webkit-color-swatch {
    border: none;
    border-radius: 50%;
  }

  .accent-custom span {
    font-family: var(--font-mono);
  }

  /* Phone: larger under the finger, still the eight on one line. */
  :global(:root[data-platform="android"]) .accent-swatch {
    width: min(32px, calc((100% - 42px) / 8));
    height: auto;
    aspect-ratio: 1;
  }

  :global([data-theme="studio"]) .accent-theme,
  :global([data-theme="studio"]) .accent-custom,
  :global([data-theme="studio"]) .accent-swatch {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .accent-theme,
  :global([data-theme="atelier"]) .accent-custom {
    border-radius: 2px;
  }
</style>
