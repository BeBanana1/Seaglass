<script lang="ts">
  // Settings › Playback › Equalizer (gitea#428): switch, chosen profile, AutoEQ import,
  // filter editing and response curve. The rules (bounds, parsing of the AutoEQ
  // file) are on the Rust side (`player::eq`, `player::autoeq`); here, display and input.
  import type { EqProfile, EqSettings } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import EqualizerImport from "./equalizer/EqualizerImport.svelte";
  import EqualizerProfile from "./equalizer/EqualizerProfile.svelte";

  let {
    settings,
    disabled = false,
    onchange,
  }: {
    settings: EqSettings;
    disabled?: boolean;
    /** Saves the new settings (the backend validates them and applies them live). */
    onchange: (next: EqSettings) => void;
  } = $props();

  /** Same bounds as `player::eq`, to guide input; the backend checks them again. */
  const MAX_PROFILES = 32;

  const active = $derived(settings.profiles.find((p) => p.id === settings.active) ?? null);
  let importing = $state(false);

  function save(next: Partial<EqSettings>) {
    onchange({ ...settings, ...next });
  }

  function nextId(): number {
    return Math.max(0, ...settings.profiles.map((p) => p.id)) + 1;
  }

  function addProfile(profile: EqProfile) {
    if (settings.profiles.length >= MAX_PROFILES) {
      pushToast({ level: "error", message: t.equalizer.maxProfiles(MAX_PROFILES) });
      return;
    }
    save({ enabled: true, active: profile.id, profiles: [...settings.profiles, profile] });
  }

  function newProfile() {
    const id = nextId();
    addProfile({ id, name: t.equalizer.newProfileName(id), preamp: null, filters: [] });
  }

  function importProfile(parsed: EqProfile, name: string) {
    const id = nextId();
    addProfile({ ...parsed, id, name: name || t.equalizer.newProfileName(id) });
    importing = false;
  }

  function deleteProfile() {
    if (!active) return;
    const profiles = settings.profiles.filter((p) => p.id !== active.id);
    save({
      profiles,
      active: profiles[0]?.id ?? null,
      enabled: settings.enabled && profiles.length > 0,
    });
  }

  /** Edits the chosen profile. */
  function updateActive(change: Partial<EqProfile>) {
    if (!active) return;
    save({
      profiles: settings.profiles.map((p) => (p.id === active.id ? { ...p, ...change } : p)),
    });
  }
</script>

<div class="eq-settings">
  <label class="setting-row">
    <span class="text">
      <span class="setting-label">{t.equalizer.enable}</span>
      <span class="hint">{t.equalizer.enableHint}</span>
    </span>
    <button
      class="setting-switch"
      class:on={settings.enabled}
      role="switch"
      aria-checked={settings.enabled}
      aria-label={t.equalizer.enable}
      disabled={disabled || !active}
      onclick={() => save({ enabled: !settings.enabled })}
    >
      <span class="knob"></span>
    </button>
  </label>

  <div class="eq-toolbar">
    {#if settings.profiles.length}
      <label class="field">
        <span class="hint">{t.equalizer.profile}</span>
        <select
          class="eq-select"
          value={settings.active ?? ""}
          {disabled}
          onchange={(e) => save({ active: Number((e.currentTarget as HTMLSelectElement).value) })}
        >
          {#each settings.profiles as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
      </label>
    {:else}
      <p class="hint">{t.equalizer.noProfile}</p>
    {/if}
    <div class="actions">
      <button class="eq-button" {disabled} onclick={() => (importing = !importing)}>
        {t.equalizer.importAction}
      </button>
      <button class="eq-button" {disabled} onclick={newProfile}>{t.equalizer.newProfile}</button>
    </div>
  </div>

  {#if importing}
    <EqualizerImport onimport={importProfile} oncancel={() => (importing = false)} />
  {/if}

  {#if active}
    <EqualizerProfile
      profile={active}
      {disabled}
      onchange={updateActive}
      ondelete={deleteProfile}
    />
  {/if}
</div>

<style>
  .eq-settings {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px 24px;
    max-width: 640px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .text,
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .setting-label {
    font-weight: 500;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .eq-toolbar {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 10px 16px;
    max-width: 640px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .eq-select {
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    background: var(--bg-hover);
  }

  .eq-button {
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--text);
    cursor: pointer;
  }

  .eq-button:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .eq-button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  /* Switch reused from Settings: the themes already style it by its class name. */
  .setting-switch {
    position: relative;
    flex-shrink: 0;
    width: 40px;
    height: 22px;
    border-radius: 999px;
    background: var(--bg-hover);
    box-shadow: inset 0 0 0 1px var(--border);
    transition: background var(--motion-fast);
  }

  .setting-switch .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-muted);
    transition:
      transform var(--motion-fast),
      background var(--motion-fast);
  }

  .setting-switch.on {
    background: var(--accent);
  }

  .setting-switch.on .knob {
    transform: translateX(18px);
    background: var(--accent-contrast);
  }

  .setting-switch:disabled {
    opacity: 0.6;
  }
</style>
