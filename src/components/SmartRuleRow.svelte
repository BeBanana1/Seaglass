<script lang="ts">
  // Single rule row in `SmartListEditor` (#153).
  import type { PlayCountOp, SmartPeriod, SmartRule } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import {
    defaultPeriod,
    defaultRule,
    PERIOD_KINDS,
    RULE_KINDS,
    type PeriodKind,
    type RuleKind,
  } from "../lib/smartRules";
  import { typedInteger } from "../lib/typedInteger";
  import Icon from "./Icon.svelte";

  let {
    rule,
    canRemove,
    onChange,
    onRemove,
  }: {
    rule: SmartRule;
    canRemove: boolean;
    onChange: (next: SmartRule) => void;
    onRemove: () => void;
  } = $props();

  const e = $derived(t.views.smart.editor);

  function setKind(kind: RuleKind) {
    if (kind !== rule.kind) onChange(defaultRule(kind));
  }

  function setPeriodKind(kind: PeriodKind) {
    if (rule.kind !== "playCount" && rule.kind !== "liked") return;
    onChange({ ...rule, period: defaultPeriod(kind) });
  }

  /** Applies an entered number, if it is within bounds. Once the entry is over (`clamp`), it is
   *  brought back to them, and the field shows what is kept, `current` if there is no number in it:
   *  Svelte does not write a value that stays the same again (#460). */
  function applyInt(
    input: HTMLInputElement,
    min: number,
    max: number,
    clamp: boolean,
    current: number,
    apply: (n: number) => void,
  ) {
    const kept = typedInteger(input.value, min, max);
    if (clamp) input.value = String(kept ?? current);
    else if (kept !== Math.round(input.valueAsNumber)) return;
    if (kept !== null) apply(kept);
  }

  function setPeriodValue(period: SmartPeriod, input: HTMLInputElement, clamp: boolean) {
    if (rule.kind !== "playCount" && rule.kind !== "liked") return;
    switch (period.kind) {
      case "lastDays":
        applyInt(input, 1, 3650, clamp, period.days, (days) =>
          onChange({ ...rule, period: { kind: "lastDays", days } }),
        );
        break;
      case "lastMonths":
        applyInt(input, 1, 120, clamp, period.months, (months) =>
          onChange({ ...rule, period: { kind: "lastMonths", months } }),
        );
        break;
      case "year":
        applyInt(input, 1970, 2100, clamp, period.year, (year) =>
          onChange({ ...rule, period: { kind: "year", year } }),
        );
        break;
    }
  }
</script>

<div class="rule-row">
  <div class="rule-fields">
    <select
      class="rule-kind"
      aria-label={e.ruleKindLabel}
      value={rule.kind}
      onchange={(ev) => setKind((ev.currentTarget as HTMLSelectElement).value as RuleKind)}
    >
      {#each RULE_KINDS as kind (kind)}
        <option value={kind}>{e.ruleKinds[kind]}</option>
      {/each}
    </select>

    {#if rule.kind === "playCount"}
      {@const minCount = rule.op === "atLeast" ? 1 : 0}
      <select
        aria-label={e.playOpLabel}
        value={rule.op}
        onchange={(ev) => {
          const op = (ev.currentTarget as HTMLSelectElement).value as PlayCountOp;
          const count = op === "atLeast" ? Math.max(1, rule.count) : rule.count;
          onChange({ ...rule, op, count });
        }}
      >
        <option value="atLeast">{e.playOps.atLeast}</option>
        <option value="atMost">{e.playOps.atMost}</option>
      </select>

      <span class="number-unit">
        <input
          type="number"
          aria-label={e.playCountValueLabel}
          min={minCount}
          max={100000}
          value={rule.count}
          oninput={(ev) =>
            applyInt(ev.currentTarget, minCount, 100000, false, rule.count, (count) =>
              onChange({ ...rule, count }),
            )}
          onchange={(ev) =>
            applyInt(ev.currentTarget, minCount, 100000, true, rule.count, (count) =>
              onChange({ ...rule, count }),
            )}
        />
        <span class="unit">{e.times}</span>
      </span>

      <select
        aria-label={e.periodLabel}
        value={rule.period?.kind ?? "allTime"}
        onchange={(ev) =>
          setPeriodKind((ev.currentTarget as HTMLSelectElement).value as PeriodKind)}
      >
        {#each PERIOD_KINDS as p (p)}
          <option value={p}>{e.periods[p]}</option>
        {/each}
      </select>

      {#if rule.period}
        {@const period = rule.period}
        <span class="number-unit">
          <input
            type="number"
            aria-label={e.periodValueLabel}
            min={period.kind === "year" ? 1970 : 1}
            max={period.kind === "year" ? 2100 : period.kind === "lastDays" ? 3650 : 120}
            value={period.kind === "lastDays"
              ? period.days
              : period.kind === "lastMonths"
                ? period.months
                : period.year}
            oninput={(ev) => setPeriodValue(period, ev.currentTarget, false)}
            onchange={(ev) => setPeriodValue(period, ev.currentTarget, true)}
          />
          {#if period.kind === "lastDays"}
            <span class="unit">{e.daysUnit}</span>
          {:else if period.kind === "lastMonths"}
            <span class="unit">{e.monthsUnit}</span>
          {/if}
        </span>
      {/if}
    {:else if rule.kind === "notPlayedFor"}
      <span class="number-unit">
        <input
          type="number"
          aria-label={e.periodValueLabel}
          min={1}
          max={120}
          value={rule.months}
          oninput={(ev) =>
            applyInt(ev.currentTarget, 1, 120, false, rule.months, (months) =>
              onChange({ kind: "notPlayedFor", months }),
            )}
          onchange={(ev) =>
            applyInt(ev.currentTarget, 1, 120, true, rule.months, (months) =>
              onChange({ kind: "notPlayedFor", months }),
            )}
        />
        <span class="unit">{e.monthsUnit}</span>
      </span>
    {:else if rule.kind === "liked"}
      <select
        aria-label={e.periodLabel}
        value={rule.period?.kind ?? "allTime"}
        onchange={(ev) =>
          setPeriodKind((ev.currentTarget as HTMLSelectElement).value as PeriodKind)}
      >
        {#each PERIOD_KINDS as p (p)}
          <option value={p}>{e.periods[p]}</option>
        {/each}
      </select>

      {#if rule.period}
        {@const period = rule.period}
        <span class="number-unit">
          <input
            type="number"
            aria-label={e.periodValueLabel}
            min={period.kind === "year" ? 1970 : 1}
            max={period.kind === "year" ? 2100 : period.kind === "lastDays" ? 3650 : 120}
            value={period.kind === "lastDays"
              ? period.days
              : period.kind === "lastMonths"
                ? period.months
                : period.year}
            oninput={(ev) => setPeriodValue(period, ev.currentTarget, false)}
            onchange={(ev) => setPeriodValue(period, ev.currentTarget, true)}
          />
          {#if period.kind === "lastDays"}
            <span class="unit">{e.daysUnit}</span>
          {:else if period.kind === "lastMonths"}
            <span class="unit">{e.monthsUnit}</span>
          {/if}
        </span>
      {/if}
    {:else if rule.kind === "explicit"}
      <select
        aria-label={e.explicitLabel}
        value={rule.explicit ? "yes" : "no"}
        onchange={(ev) =>
          onChange({
            kind: "explicit",
            explicit: (ev.currentTarget as HTMLSelectElement).value === "yes",
          })}
      >
        <option value="no">{e.nonExplicitOnly}</option>
        <option value="yes">{e.explicitOnly}</option>
      </select>
    {/if}
  </div>

  {#if canRemove}
    <button
      type="button"
      class="rule-remove"
      onclick={onRemove}
      aria-label={e.removeRule}
      title={e.removeRule}
    >
      <Icon name="close" size={16} />
    </button>
  {/if}
</div>

<style>
  .rule-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .rule-fields {
    display: flex;
    flex-wrap: wrap;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  select,
  input {
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    background: var(--bg);
    font: inherit;
    font-size: 13px;
  }

  input[type="number"] {
    width: 78px;
    font-variant-numeric: tabular-nums;
  }

  .number-unit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .unit {
    font-size: 13px;
    color: var(--text-muted);
  }

  .rule-remove {
    flex-shrink: 0;
    padding: 6px;
    border-radius: var(--radius);
    color: var(--text-muted);
  }

  .rule-remove:hover {
    color: var(--danger);
    background: var(--bg-hover);
  }

  :global([data-theme="studio"]) .rule-row,
  :global([data-theme="studio"]) select,
  :global([data-theme="studio"]) input {
    border-radius: 0;
  }
</style>
