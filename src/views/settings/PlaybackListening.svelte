<!-- Settings › Playback, second part: normalization, equalizer, shuffle, end of the queue,
     content filter, blocked items, startup. -->
<script lang="ts">
  import type { EqSettings, Normalization } from "../../lib/ipc";
  import { setContentFilter, ui } from "../../lib/stores/ui.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import { MAX_SUGGESTION_INTERVAL, MIN_SUGGESTION_INTERVAL } from "../../lib/suggestions";
  import EqualizerSettings from "../../components/EqualizerSettings.svelte";
  import BlockedList from "../../components/BlockedList.svelte";
  import NumberStepper from "../../components/NumberStepper.svelte";
  import { fail, type SettingsState } from "./state.svelte";
  import SettingSwitch from "../../components/SettingSwitch.svelte";
  import RadioGroup from "../../components/RadioGroup.svelte";

  let { s }: { s: SettingsState } = $props();

  const desktop = $derived(!platform.mobile);

  const NORMALIZATION_MODES: Normalization[] = ["off", "track", "album"];

  const playback = $derived(s.playback);
  const normalization = $derived(playback?.normalization ?? null);
  /** Exclusive mode (gitea#245): normalization is suspended, its choices grayed out. */
  const exclusive = $derived(s.exclusive);

  function setNormalization(mode: Normalization) {
    void s.savePlayback({ normalization: mode });
  }

  const setEqualizer = (equalizer: EqSettings) => s.savePlayback({ equalizer });

  function toggleResumeOnLaunch() {
    void s.savePlayback((p) => ({ resumeOnLaunch: !p.resumeOnLaunch }));
  }

  function toggleAutoRadio() {
    void s.savePlayback((p) => ({ autoRadio: !p.autoRadio }));
  }

  const setSuggestionInterval = (suggestionInterval: number) =>
    s.savePlayback({ suggestionInterval });

  async function toggleHideExplicit() {
    try {
      await setContentFilter({
        ...ui.settings.content,
        hideExplicit: !ui.settings.content.hideExplicit,
      });
    } catch (e) {
      fail(e);
    }
  }

  async function toggleHideAi() {
    try {
      await setContentFilter({ ...ui.settings.content, hideAi: !ui.settings.content.hideAi });
    } catch (e) {
      fail(e);
    }
  }
</script>

<div class="group">
  <h2>{t.settings.normalization}</h2>
  <p class="hint">{t.settings.normalizationHint}</p>
  <RadioGroup
    options={NORMALIZATION_MODES}
    value={normalization}
    label={t.settings.normalization}
    disabled={normalization === null || exclusive}
    look="words"
    text={(mode) => t.settings.normalizationModes[mode].label}
    onchange={(mode) => setNormalization(mode)}
  />
  <p class="note">
    {exclusive
      ? t.settings.normalizationExclusive
      : normalization
        ? t.settings.normalizationModes[normalization].note
        : ""}
  </p>
</div>
<!-- Equalizer (gitea#428, Android gitea#467). -->
{#if playback}
  <div class="group">
    <h2>{t.equalizer.title}</h2>
    <p class="hint">{t.equalizer.hint}</p>
    <EqualizerSettings settings={playback.equalizer} onchange={setEqualizer} />
  </div>
{/if}
<!-- Suggestions mixed into a list (#379): how often (#394), a button of the player turns them on
     (#438). -->
{#if playback}
  <div class="group">
    <h2>{t.settings.suggestions}</h2>
    <p class="hint">{t.settings.suggestionsHint}</p>
    <div class="setting-row">
      <span class="setting-label">{t.settings.suggestionInterval}</span>
      <NumberStepper
        value={playback.suggestionInterval}
        min={MIN_SUGGESTION_INTERVAL}
        max={MAX_SUGGESTION_INTERVAL}
        label={t.settings.suggestionInterval}
        onchange={setSuggestionInterval}
      />
    </div>
  </div>
{/if}
<div class="group">
  <h2>{t.settings.queueEnd}</h2>
  <SettingSwitch
    label={t.settings.autoRadio}
    hint={t.settings.autoRadioHint}
    on={playback?.autoRadio === true}
    disabled={playback === null}
    onclick={toggleAutoRadio}
  />
</div>
<!-- gitea#368: content filter, applied on the Rust side to the lists loaded afterwards. -->
<div class="group">
  <h2>{t.settings.content}</h2>
  <SettingSwitch
    label={t.settings.hideExplicit}
    hint={t.settings.hideExplicitHint}
    on={ui.settings.content.hideExplicit}
    onclick={toggleHideExplicit}
  />
  <SettingSwitch
    label={t.settings.hideAi}
    hint={t.settings.hideAiHint}
    on={ui.settings.content.hideAi}
    onclick={toggleHideAi}
  />
</div>
<!-- gitea#334: blocks saved with the service (a track's menu blocks it). -->
<div class="group">
  <h2>{t.settings.blocked}</h2>
  <p class="hint">{t.settings.blockedHint}</p>
  <BlockedList />
</div>
{#if desktop}
  <div class="group">
    <h2>{t.settings.startup}</h2>
    <SettingSwitch
      label={t.settings.resumeOnLaunch}
      hint={t.settings.resumeOnLaunchHint}
      on={playback?.resumeOnLaunch === true}
      disabled={playback === null}
      onclick={toggleResumeOnLaunch}
    />
  </div>
{/if}

<style>
  .group {
    margin: 0 10px 28px;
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

  .note {
    margin: 12px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    max-width: 640px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .setting-row .setting-label {
    font-weight: 500;
  }

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
  }

  :global([data-theme="atelier"]) .setting-row {
    background: transparent;
  }
</style>
