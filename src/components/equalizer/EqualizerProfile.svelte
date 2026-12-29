<script lang="ts">
  // Active equalizer profile editor (gitea#428): curve, band sliders (#364), name, and the
  // detailed settings, folded by default.
  import { onDestroy, untrack } from "svelte";
  import { commands, type EqProfile } from "../../lib/ipc";
  import { defaultBands } from "../../lib/eqBands";
  import { effectivePreamp } from "../../lib/eqCurve";
  import { gainLabel } from "../../lib/format";
  import { GainDraft } from "../../lib/gainDraft.svelte";
  import { t } from "../../lib/i18n.svelte";
  import EqualizerCurve from "./EqualizerCurve.svelte";
  import EqualizerFilters from "./EqualizerFilters.svelte";
  import EqualizerSliders from "./EqualizerSliders.svelte";

  let {
    profile,
    disabled = false,
    detailed = $bindable(false),
    onchange,
    ondelete,
  }: {
    /** Always the same one: the caller creates an editor per profile. */
    profile: EqProfile;
    disabled?: boolean;
    detailed?: boolean;
    onchange: (id: number, change: Partial<EqProfile>) => Promise<void>;
    ondelete: () => void;
  } = $props();

  // Read once: the last gain is still saved while the editor goes away, to its own profile.
  const id = untrack(() => profile.id);
  const save = (change: Partial<EqProfile>) => onchange(id, change);

  const draft = new GainDraft(
    (filters) => save({ filters }),
    (filters) =>
      commands.previewEqGains(
        id,
        filters.map((f) => f.gain),
      ),
  );
  /** Profile with the gains being set: everything here follows the slider. */
  const shown = $derived(draft.filters ? { ...profile, filters: draft.filters } : profile);
  onDestroy(() => void draft.saveNow());

  function saveDetailed({ filters, ...rest }: Partial<EqProfile>) {
    if (filters) void draft.replace(filters);
    else void save(rest);
  }

  function rename(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const name = input.value.trim();
    // Refused or trimmed: the field shows the name kept.
    input.value = name || profile.name;
    if (name && name !== profile.name) save({ name });
  }
</script>

<div class="setting-row eq-profile">
  <EqualizerCurve profile={shown} />

  {#if shown.filters.length}
    <EqualizerSliders filters={shown.filters} saved={profile.filters} {disabled} {draft} />
    {#if profile.preamp === null}
      <p class="hint">{t.equalizer.preampAutoHint(gainLabel(effectivePreamp(shown)))}</p>
    {/if}
  {:else}
    <div class="eq-empty">
      <p class="hint">{t.equalizer.noFilter}</p>
      <button class="eq-button" {disabled} onclick={() => save({ filters: defaultBands() })}>
        {t.equalizer.addBands}
      </button>
    </div>
  {/if}

  <label class="field">
    <span class="hint">{t.equalizer.name}</span>
    <input class="eq-input" maxlength="80" value={profile.name} {disabled} onchange={rename} />
  </label>

  <div class="actions">
    <button class="eq-button" aria-expanded={detailed} onclick={() => (detailed = !detailed)}>
      {t.equalizer.detailed}
    </button>
    <button class="eq-button danger" {disabled} onclick={ondelete}>
      {t.equalizer.deleteProfile}
    </button>
  </div>

  {#if detailed}
    <EqualizerFilters profile={shown} {disabled} onchange={saveDetailed} />
  {/if}
</div>

<style>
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

  /* `nowrap`: a column that wraps takes the width of its widest child, and the sliders of a phone
     would widen the card instead of scrolling. */
  .eq-profile {
    flex-flow: column nowrap;
    align-items: stretch;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .eq-empty {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 16px;
  }

  .eq-input {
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

  .eq-button.danger {
    color: var(--danger);
  }

  .eq-button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
