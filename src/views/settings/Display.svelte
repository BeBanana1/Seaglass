<!-- Settings › Display (#513): what goes for the whole app, whatever the theme: language, size, comfort
     (#529), animations, lyrics above the bar, easter eggs. -->
<script lang="ts">
  import type { LanguagePref } from "../../lib/ipc";
  import {
    BAR_BUTTONS,
    barButtonShown,
    LYRICS_SIZES,
    MOTIONS,
    serializeUiSave,
    setBarButtonShown,
    setEasterEggs,
    setMotion,
    setLyricsCaption,
    setLyricsSize,
    setTrackRows,
    setZoom,
    TRACK_ROWS,
    ui,
    ZOOM_LEVELS,
  } from "../../lib/stores/ui.svelte";
  import { setLanguage, t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import { translateWhatsNew } from "../../lib/stores/whatsNew.svelte";
  import { fail } from "./state.svelte";
  import SettingSwitch from "../../components/SettingSwitch.svelte";
  import Switch from "../../components/Switch.svelte";
  import RadioGroup from "../../components/RadioGroup.svelte";

  const desktop = $derived(!platform.mobile);

  const LANGUAGES: LanguagePref[] = ["system", "fr", "en"];

  async function chooseLanguage(pref: LanguagePref) {
    if (pref === ui.settings.language) return;
    try {
      await serializeUiSave(async () => {
        await setLanguage(pref);
        ui.settings = { ...ui.settings, language: pref };
        await translateWhatsNew();
      });
    } catch (e) {
      fail(e);
    }
  }
</script>

<p class="intro">{t.settings.displayHint}</p>
<div class="group">
  <h2>{t.settings.language}</h2>
  <p class="hint">{t.settings.languageHint}</p>
  <RadioGroup
    options={LANGUAGES}
    value={ui.settings.language}
    label={t.settings.language}
    text={(lang) => t.settings.languages[lang]}
    lang={(lang) => (lang === "system" ? undefined : lang)}
    onchange={(lang) => chooseLanguage(lang)}
  />
</div>
{#if desktop}
  <div class="group">
    <h2>{t.settings.zoom}</h2>
    <p class="hint">{t.settings.zoomHint}</p>
    <RadioGroup
      options={ZOOM_LEVELS}
      value={ui.settings.zoom}
      label={t.settings.zoom}
      text={(level) => t.format.percent(level)}
      onchange={(level) => setZoom(level).catch(fail)}
    />
  </div>
{/if}
<div class="group">
  <h2>{t.settings.comfort}</h2>
  <p class="hint">{desktop ? t.settings.comfortHint : t.settings.comfortHintMobile}</p>
  <div class="options">
    {#if desktop}
      <div class="option">
        <h3>{t.settings.trackRows}</h3>
        <RadioGroup
          options={TRACK_ROWS}
          value={ui.settings.trackRows}
          label={t.settings.trackRows}
          text={(rows) => t.settings.trackRowsChoices[rows]}
          onchange={(rows) => setTrackRows(rows).catch(fail)}
        />
      </div>
    {/if}
    <div class="option">
      <h3>{t.settings.lyricsSize}</h3>
      <RadioGroup
        options={LYRICS_SIZES}
        value={ui.settings.lyricsSize}
        label={t.settings.lyricsSize}
        text={(size) => t.settings.lyricsSizes[size]}
        onchange={(size) => setLyricsSize(size).catch(fail)}
      />
    </div>
    {#if desktop}
      <div class="option" role="group" aria-label={t.settings.barButtons}>
        <h3>{t.settings.barButtons}</h3>
        <p class="note">{t.settings.barButtonsHint}</p>
        {#each BAR_BUTTONS as button (button)}
          <label class="switch-row">
            <span>{t.settings.barButtonNames[button]}</span>
            <Switch
              on={barButtonShown(button)}
              label={t.settings.barButtonNames[button]}
              onclick={() => setBarButtonShown(button, !barButtonShown(button)).catch(fail)}
            />
          </label>
        {/each}
      </div>
    {/if}
  </div>
</div>
<div class="group">
  <h2>{t.settings.motion}</h2>
  <p class="hint">{t.settings.motionHint}</p>
  <RadioGroup
    options={MOTIONS}
    value={ui.settings.motion}
    label={t.settings.motion}
    text={(motion) => t.settings.motions[motion]}
    onchange={(motion) => setMotion(motion).catch(fail)}
  />
</div>
{#if desktop}
  <div class="group">
    <SettingSwitch
      label={t.settings.lyricsCaption}
      hint={t.settings.lyricsCaptionHint}
      on={ui.settings.lyricsCaption}
      onclick={() => setLyricsCaption(!ui.settings.lyricsCaption).catch(fail)}
    />
  </div>
{/if}
<!-- gitea#399: easter eggs (dates, searches), on by default. -->
<div class="group">
  <SettingSwitch
    label={t.settings.eggs}
    hint={t.settings.eggsHint}
    on={ui.settings.easterEggs}
    onclick={() => setEasterEggs(!ui.settings.easterEggs).catch(fail)}
  />
</div>

<style>
  .group {
    margin: 0 10px 28px;
  }

  .intro {
    margin: 0 10px 20px;
    font-size: 13px;
    color: var(--text-muted);
  }

  h2 {
    margin: 0 0 4px;
    font-size: 17px;
  }

  .hint {
    margin: 0 0 14px;
    max-width: 640px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .option {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }

  .note {
    margin: -4px 0 0;
    max-width: 640px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    width: min(100%, 320px);
    font-size: 13px;
  }
</style>
