<script lang="ts">
  // Settings › Playback › Equalizer (gitea#428): switch, chosen profile, AutoEQ import,
  // band sliders (#364), filter editing and response curve. The rules (bounds, parsing of the AutoEQ
  // file) are on the Rust side (`player::eq`, `player::autoeq`); here, display and input.
  import { untrack } from "svelte";
  import type { EqProfile, EqSettings } from "../lib/ipc";
  import { defaultBands } from "../lib/eqBands";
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
    /** Saves the new settings (the backend validates them and applies them live); resolves once
     *  `settings` is up to date, or unchanged on failure. */
    onchange: (next: EqSettings) => Promise<void>;
  } = $props();

  /** Same bounds as `player::eq`, to guide input; the backend checks them again. */
  const MAX_PROFILES = 32;

  const active = $derived(settings.profiles.find((p) => p.id === settings.active) ?? null);
  let importing = $state(false);
  /** Detailed settings unfolded; kept from one profile to the next. */
  let detailed = $state(false);

  // Settings as last asked for, ahead of `settings` while a save is running. Every change starts
  // from them: a gain saved as its slider is left would otherwise undo the change made meanwhile,
  // such as another profile chosen.
  let latest = untrack(() => settings);
  let saving = 0;
  $effect.pre(() => {
    const received = settings;
    if (!saving) latest = received;
  });

  async function save(next: Partial<EqSettings>): Promise<void> {
    latest = { ...latest, ...next };
    saving++;
    try {
      await onchange(latest);
    } finally {
      // What was really saved: a refused change is dropped.
      if (--saving === 0) latest = settings;
    }
  }

  /** Without a profile, turning the equalizer on starts from ten flat bands. */
  function toggle() {
    if (active) save({ enabled: !latest.enabled });
    else if (latest.profiles.length) save({ enabled: true, active: latest.profiles[0].id });
    else newProfile();
  }

  function nextId(): number {
    return Math.max(0, ...latest.profiles.map((p) => p.id)) + 1;
  }

  function addProfile(profile: EqProfile) {
    if (latest.profiles.length >= MAX_PROFILES) {
      pushToast({ level: "error", message: t.equalizer.maxProfiles(MAX_PROFILES) });
      return;
    }
    save({ enabled: true, active: profile.id, profiles: [...latest.profiles, profile] });
  }

  function newProfile() {
    const id = nextId();
    addProfile({ id, name: t.equalizer.newProfileName(id), preamp: null, filters: defaultBands() });
  }

  function importProfile(parsed: EqProfile, name: string) {
    const id = nextId();
    addProfile({ ...parsed, id, name: name || t.equalizer.newProfileName(id) });
    importing = false;
  }

  function deleteProfile() {
    if (!active) return;
    const profiles = latest.profiles.filter((p) => p.id !== active.id);
    save({
      profiles,
      active: profiles[0]?.id ?? null,
      enabled: latest.enabled && profiles.length > 0,
    });
  }

  async function updateProfile(id: number, change: Partial<EqProfile>) {
    // Deleted meanwhile: nothing left to update.
    if (!latest.profiles.some((p) => p.id === id)) return;
    await save({
      profiles: latest.profiles.map((p) => (p.id === id ? { ...p, ...change } : p)),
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
      {disabled}
      onclick={toggle}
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
    <!-- One editor per profile: a gain not saved yet never ends up in another one. -->
    {#key active.id}
      <EqualizerProfile
        profile={active}
        {disabled}
        bind:detailed
        onchange={updateProfile}
        ondelete={deleteProfile}
      />
    {/key}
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
