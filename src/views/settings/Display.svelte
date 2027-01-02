<!-- Settings › Display (#513): what goes for the whole app, whatever the theme: language, size, animations,
     lyrics above the bar, easter eggs. -->
<script lang="ts">
  import type { LanguagePref } from "../../lib/ipc";
  import {
    MOTIONS,
    serializeUiSave,
    setEasterEggs,
    setMotion,
    setLyricsCaption,
    setZoom,
    ui,
    ZOOM_LEVELS,
  } from "../../lib/stores/ui.svelte";
  import { setLanguage, t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import { translateWhatsNew } from "../../lib/stores/whatsNew.svelte";
  import { fail } from "./state.svelte";
  import SettingSwitch from "../../components/SettingSwitch.svelte";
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
</style>
