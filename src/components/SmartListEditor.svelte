<script lang="ts">
  // Create or edit a custom smart playlist (#153). Modeled on `PlaylistEditor.svelte`, also for an
  // answer that comes once the dialog is closed (#415).
  import { onDestroy, onMount } from "svelte";
  import {
    commands,
    type CustomSmartList,
    type CustomSmartListInput,
    type SmartPreset,
    type SmartRule,
    type SmartSort,
  } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { modal } from "../lib/modal";
  import {
    DEFAULT_SMART_LIMIT,
    defaultRule,
    MAX_SMART_LIMIT,
    MAX_SMART_RULES,
  } from "../lib/smartRules";
  import Icon from "./Icon.svelte";
  import SmartRuleRow from "./SmartRuleRow.svelte";

  const SORTS: SmartSort[] = ["mostPlayed", "recentlyPlayed", "recentlyLiked", "random"];

  let {
    list,
    onClose,
    onSaved,
    onDeleted,
  }: {
    list?: CustomSmartList;
    onClose: () => void;
    /** `open`: the dialog was still there when the answer came. */
    onSaved: (saved: CustomSmartList, open: boolean) => void;
    onDeleted?: (id: string, name: string) => void;
  } = $props();

  const e = $derived(t.views.smart.editor);
  // Starting values copied once: the dialog is recreated on every opening.
  // svelte-ignore state_referenced_locally
  let name = $state(list?.name ?? "");
  // svelte-ignore state_referenced_locally
  let rules = $state<SmartRule[]>(
    list ? (JSON.parse(JSON.stringify(list.rules)) as SmartRule[]) : [defaultRule("playCount")],
  );
  // svelte-ignore state_referenced_locally
  let sort = $state<SmartSort>(list?.sort ?? "mostPlayed");
  // svelte-ignore state_referenced_locally
  let limit = $state<number>(list?.limit ?? DEFAULT_SMART_LIMIT);
  let presets = $state<SmartPreset[]>([]);
  let confirming = $state(false);
  let busy = $state(false);
  let nameInput = $state<HTMLInputElement>();
  let dialog = $state<HTMLElement>();

  /** Closed before the answer: `onClose` would close the editor opened since. */
  let closed = false;
  onDestroy(() => (closed = true));

  onMount(() => {
    if (!list) {
      commands
        .smartListPresets()
        .then((loaded) => (presets = loaded))
        .catch(() => {});
    }
  });

  $effect(() => {
    requestAnimationFrame(() => nameInput?.focus());
  });

  $effect(() => {
    // The confirmation takes focus so that Enter does not delete by mistake.
    if (confirming)
      requestAnimationFrame(() => dialog?.querySelector<HTMLElement>(".cancel")?.focus());
  });

  function applyPreset(preset: SmartPreset) {
    if (!name.trim()) name = t.views.smart.names[preset.list];
    rules = JSON.parse(JSON.stringify(preset.rules)) as SmartRule[];
    sort = preset.sort;
    limit = preset.limit;
  }

  function addRule() {
    if (rules.length >= MAX_SMART_RULES) return;
    rules = [...rules, defaultRule("hiResOnly")];
  }

  function updateRule(index: number, next: SmartRule) {
    rules = rules.map((r, i) => (i === index ? next : r));
  }

  function removeRule(index: number) {
    if (rules.length <= 1) return;
    rules = rules.filter((_, i) => i !== index);
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || rules.length === 0 || busy) return;
    busy = true;
    const cleanLimit = Math.max(
      1,
      Math.min(MAX_SMART_LIMIT, Math.round(Number(limit) || DEFAULT_SMART_LIMIT)),
    );
    const input: CustomSmartListInput = {
      name: trimmed,
      rules,
      sort,
      limit: cleanLimit,
    };
    try {
      const saved = list
        ? await commands.updateCustomSmartList(list.id, input)
        : await commands.createCustomSmartList(input);
      onSaved(saved, !closed);
      if (!closed) onClose();
    } catch (err) {
      pushToast({ level: "error", message: String(err) });
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!list || busy) return;
    // Read before the request: `list` is the page's, which may show another one afterwards.
    const { id, name: deleted } = list;
    busy = true;
    try {
      await commands.deleteCustomSmartList(id);
      onDeleted?.(id, deleted);
      if (!closed) onClose();
    } catch (err) {
      pushToast({ level: "error", message: String(err) });
      busy = false;
    }
  }

  /** Esc, and Back on Android: leaves the confirmation first. */
  function dismiss() {
    if (confirming) confirming = false;
    else onClose();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    dismiss();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="editor-backdrop" onclick={(event) => event.target === event.currentTarget && onClose()}>
  <div
    class="smart-editor"
    role="dialog"
    aria-modal="true"
    aria-labelledby="smart-editor-title"
    use:modal={dismiss}
    tabindex="-1"
    onkeydown={onKeydown}
    bind:this={dialog}
  >
    <header>
      <h3 id="smart-editor-title" class="display">
        {confirming ? e.deleteTitle : list ? e.editTitle : e.createTitle}
      </h3>
      <button class="close" onclick={onClose} aria-label={t.common.close}>
        <Icon name="close" />
      </button>
    </header>

    {#if confirming && list}
      <p class="confirm-text">{e.deleteConfirm(list.name)}</p>
      <div class="buttons">
        <button class="cancel" onclick={() => (confirming = false)} disabled={busy}>
          {e.cancel}
        </button>
        <button class="danger" onclick={remove} disabled={busy}>{e.delete}</button>
      </div>
    {:else}
      <form onsubmit={save}>
        {#if !list && presets.length > 0}
          <div class="field-group">
            <span class="field-label">{e.templates}</span>
            <div class="presets">
              {#each presets as preset (preset.list)}
                <button
                  type="button"
                  class="preset"
                  onclick={() => applyPreset(preset)}
                  disabled={busy}
                >
                  {t.views.smart.names[preset.list]}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        <label>
          <span>{e.name}</span>
          <input
            type="text"
            maxlength="100"
            placeholder={e.namePlaceholder}
            bind:value={name}
            bind:this={nameInput}
            required
          />
        </label>

        <div class="field-group">
          <div class="rules-head">
            <span class="field-label">{e.rulesLabel}</span>
            <span class="rules-hint">{e.rulesHint}</span>
          </div>
          <div class="rules-list">
            {#each rules as rule, i (i)}
              <SmartRuleRow
                {rule}
                canRemove={rules.length > 1}
                onChange={(next) => updateRule(i, next)}
                onRemove={() => removeRule(i)}
              />
            {/each}
          </div>
          {#if rules.length < MAX_SMART_RULES}
            <button type="button" class="add-rule" onclick={addRule} disabled={busy}>
              <Icon name="add" size={14} />
              {e.addRule}
            </button>
          {/if}
        </div>

        <div class="options-row">
          <label>
            <span>{e.sortLabel}</span>
            <select bind:value={sort} disabled={busy}>
              {#each SORTS as id (id)}
                <option value={id}>{e.sorts[id]}</option>
              {/each}
            </select>
          </label>
          <label>
            <span>{e.limitLabel}</span>
            <input
              type="number"
              min={1}
              max={MAX_SMART_LIMIT}
              bind:value={limit}
              disabled={busy}
              required
            />
          </label>
        </div>

        <div class="buttons">
          {#if list}
            <button
              type="button"
              class="delete-link"
              onclick={() => (confirming = true)}
              disabled={busy}
            >
              {e.deleteAction}
            </button>
          {/if}
          <span class="spacer"></span>
          <button type="button" class="cancel" onclick={onClose} disabled={busy}>{e.cancel}</button>
          <button type="submit" class="primary" disabled={busy || !name.trim()}>
            {list ? e.save : e.create}
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .editor-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgb(0 0 0 / 0.45);
  }

  .smart-editor {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: min(580px, 100%);
    max-height: min(85vh, 720px);
    overflow-y: auto;
    padding: 18px;
    border: var(--dialog-border);
    border-radius: var(--dialog-radius);
    color: var(--text);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--dialog-shadow);
  }

  .smart-editor:focus {
    outline: none;
  }

  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  h3 {
    margin: 0;
    font-size: 20px;
  }

  .close {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
  }

  .close:hover {
    color: var(--text);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  label,
  .field-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .rules-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .rules-hint {
    font-size: 12px;
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .preset {
    padding: 5px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 12px;
    color: var(--text);
    background: var(--bg-raised);
  }

  .preset:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .rules-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .add-rule {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 6px;
    padding: 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
  }

  .add-rule:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .options-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 150px;
    gap: 12px;
  }

  @media (max-width: 520px) {
    .options-row {
      grid-template-columns: 1fr;
    }
  }

  input,
  select {
    width: 100%;
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    background: var(--bg-raised);
    font: inherit;
  }

  .confirm-text {
    margin: 0;
    line-height: 1.5;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .spacer {
    flex: 1;
  }

  .buttons button {
    padding: 8px 16px;
    border-radius: var(--radius-pill);
    font-weight: 600;
  }

  .buttons button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .cancel {
    border: 1px solid var(--border);
    color: var(--text);
  }

  .cancel:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .primary {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .danger {
    color: #fff;
    background: var(--danger);
  }

  .confirm-text + .buttons {
    justify-content: flex-end;
  }

  .delete-link {
    padding-left: 0 !important;
    padding-right: 0 !important;
    font-weight: 500 !important;
    color: var(--danger);
  }

  .delete-link:hover:not(:disabled) {
    text-decoration: underline;
  }

  :global([data-theme="studio"]) input,
  :global([data-theme="studio"]) select,
  :global([data-theme="studio"]) .preset,
  :global([data-theme="studio"]) .add-rule,
  :global([data-theme="studio"]) .buttons button {
    border-radius: 0;
  }
</style>
