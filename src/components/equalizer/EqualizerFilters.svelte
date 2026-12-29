<script lang="ts">
  // Detailed settings of an equalizer profile (gitea#428): preamp and filter table, for what the
  // sliders do not set (frequency, Q, type).
  import type { EqFilter, EqFilterKind, EqProfile } from "../../lib/ipc";
  import { effectivePreamp } from "../../lib/eqCurve";
  import { num, t } from "../../lib/i18n.svelte";

  let {
    profile,
    disabled = false,
    onchange,
  }: {
    profile: EqProfile;
    disabled?: boolean;
    onchange: (change: Partial<EqProfile>) => void;
  } = $props();

  const MAX_FILTERS = 20;
  const KINDS: EqFilterKind[] = ["peaking", "lowShelf", "highShelf"];
  const RANGES = { freq: [20, 20_000], gain: [-20, 20], q: [0.1, 10] } as const;

  function updateFilter(index: number, change: Partial<EqFilter>) {
    onchange({
      filters: profile.filters.map((f, i) => (i === index ? { ...f, ...change } : f)),
    });
  }

  /** Entered value clamped to its bounds; `null` if the field is not a number. The field shows what
   *  is kept, `current` in that case: Svelte does not write a value that stays the same again. */
  function clampInput(
    e: Event,
    [min, max]: readonly [number, number],
    current: number | null,
  ): number | null {
    const input = e.currentTarget as HTMLInputElement;
    const typed = input.valueAsNumber;
    const value = Number.isFinite(typed) ? Math.min(max, Math.max(min, typed)) : null;
    input.value = String(value ?? current ?? "");
    return value;
  }

  function setNumber(index: number, key: keyof typeof RANGES, e: Event) {
    const value = clampInput(e, RANGES[key], profile.filters[index][key]);
    if (value !== null) updateFilter(index, { [key]: value });
  }

  function setPreamp(e: Event) {
    const value = clampInput(e, RANGES.gain, profile.preamp);
    if (value !== null) onchange({ preamp: value });
  }

  function addFilter() {
    if (profile.filters.length >= MAX_FILTERS) return;
    onchange({ filters: [...profile.filters, { kind: "peaking", freq: 1000, gain: 0, q: 1 }] });
  }
</script>

<div class="eq-detailed">
  <div class="eq-head">
    <label class="field">
      <span class="hint">{t.equalizer.preamp}</span>
      <input
        class="eq-input mono num"
        type="number"
        step="0.1"
        min="-20"
        max="20"
        value={profile.preamp ?? ""}
        placeholder={num(effectivePreamp(profile), { maximumFractionDigits: 1 })}
        {disabled}
        onchange={setPreamp}
      />
    </label>
    <label class="eq-check">
      <input
        type="checkbox"
        checked={profile.preamp === null}
        {disabled}
        onchange={(e) =>
          onchange({
            preamp: (e.currentTarget as HTMLInputElement).checked ? null : effectivePreamp(profile),
          })}
      />
      {t.equalizer.preampAuto}
    </label>
  </div>

  <div class="eq-table">
    <table class="eq-filters">
      <thead>
        <tr>
          <th>{t.equalizer.kind}</th>
          <th>{t.equalizer.freq}</th>
          <th>{t.equalizer.gain}</th>
          <th>{t.equalizer.q}</th>
          <th><span class="sr-only">{t.equalizer.removeFilter}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each profile.filters as f, i (i)}
          <tr>
            <td>
              <select
                class="eq-select"
                value={f.kind}
                {disabled}
                aria-label={t.equalizer.kind}
                onchange={(e) =>
                  updateFilter(i, {
                    kind: (e.currentTarget as HTMLSelectElement).value as EqFilterKind,
                  })}
              >
                {#each KINDS as kind (kind)}
                  <option value={kind}>{t.equalizer.kinds[kind]}</option>
                {/each}
              </select>
            </td>
            <td>
              <input
                class="eq-input mono num"
                type="number"
                min="20"
                max="20000"
                step="1"
                value={f.freq}
                {disabled}
                aria-label={t.equalizer.freq}
                onchange={(e) => setNumber(i, "freq", e)}
              />
            </td>
            <td>
              <input
                class="eq-input mono num"
                type="number"
                min="-20"
                max="20"
                step="0.1"
                value={f.gain}
                {disabled}
                aria-label={t.equalizer.gain}
                onchange={(e) => setNumber(i, "gain", e)}
              />
            </td>
            <td>
              <input
                class="eq-input mono num"
                type="number"
                min="0.1"
                max="10"
                step="0.01"
                value={f.q}
                {disabled}
                aria-label={t.equalizer.q}
                onchange={(e) => setNumber(i, "q", e)}
              />
            </td>
            <td>
              <button
                class="eq-remove"
                title={t.equalizer.removeFilter}
                aria-label={t.equalizer.removeFilter}
                {disabled}
                onclick={() => onchange({ filters: profile.filters.filter((_, j) => j !== i) })}
              >
                ×
              </button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="actions">
    <button
      class="eq-button"
      disabled={disabled || profile.filters.length >= MAX_FILTERS}
      onclick={addFilter}
    >
      {t.equalizer.addFilter}
    </button>
  </div>
</div>

<style>
  .eq-detailed {
    display: flex;
    flex-direction: column;
    gap: 12px;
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

  .eq-head {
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

  .eq-input,
  .eq-select {
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    background: var(--bg-hover);
  }

  .mono {
    font-family: var(--font-mono);
    font-size: 12px;
  }

  .num {
    width: 92px;
  }

  :global(:root[data-platform="android"]) .num {
    width: 68px;
  }

  .eq-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding-bottom: 6px;
    font-size: 13px;
  }

  /* Phone (gitea#467): the table scrolls on its own rather than widening the page. */
  .eq-table {
    max-width: 100%;
    overflow-x: auto;
  }

  .eq-filters {
    border-collapse: collapse;
    font-size: 13px;
  }

  .eq-filters th {
    padding: 0 8px 6px 0;
    font-size: 11px;
    font-weight: 600;
    text-align: left;
    color: var(--text-muted);
  }

  .eq-filters td {
    padding: 3px 8px 3px 0;
  }

  .eq-remove {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    font-size: 16px;
    color: var(--text-muted);
  }

  .eq-remove:hover:not(:disabled) {
    color: var(--danger);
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
</style>
