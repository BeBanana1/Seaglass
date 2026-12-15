<script lang="ts">
  // AutoEQ profile import form (gitea#428): file selection or pasted text, parsed on the Rust side.
  import { commands, type EqProfile } from "../../lib/ipc";
  import { t } from "../../lib/i18n.svelte";
  import { pushToast } from "../../lib/stores/toasts.svelte";

  let {
    onimport,
    oncancel,
  }: {
    onimport: (parsed: EqProfile, name: string) => void;
    oncancel: () => void;
  } = $props();

  const MAX_FILE = 16 * 1024;
  let importText = $state("");
  let importName = $state("");
  let busy = $state(false);

  async function pickFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    if (file.size > MAX_FILE) {
      pushToast({ level: "error", message: t.equalizer.fileTooLarge });
      return;
    }
    importText = await file.text();
    if (!importName)
      importName = file.name
        .replace(/\.txt$/i, "")
        .replace(/\s*ParametricEQ$/i, "")
        .trim();
  }

  async function confirmImport() {
    busy = true;
    try {
      const parsed = await commands.parseAutoeq(importText);
      onimport(parsed, importName.trim());
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    } finally {
      busy = false;
    }
  }
</script>

<div class="setting-row eq-import">
  <p class="hint">{t.equalizer.importHint}</p>
  <textarea
    class="eq-input mono"
    rows="6"
    placeholder={t.equalizer.importPlaceholder}
    bind:value={importText}></textarea>
  <label class="field">
    <span class="hint">{t.equalizer.name}</span>
    <input
      class="eq-input"
      maxlength="80"
      placeholder={t.equalizer.namePlaceholder}
      bind:value={importName}
    />
  </label>
  <div class="actions">
    <label class="eq-button file">
      {t.equalizer.chooseFile}
      <input type="file" accept=".txt,text/plain" onchange={pickFile} />
    </label>
    <button class="eq-button primary" disabled={busy || !importText.trim()} onclick={confirmImport}>
      {t.equalizer.confirmImport}
    </button>
    <button class="eq-button" onclick={oncancel}>{t.equalizer.cancel}</button>
  </div>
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

  .eq-import {
    flex-direction: column;
    align-items: stretch;
  }

  /* Phone (gitea#467): prevent flex children from widening the container. */
  .eq-import > * {
    min-width: 0;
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

  .eq-input {
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    color: var(--text);
    background: var(--bg-hover);
  }

  textarea.eq-input {
    width: 100%;
    resize: vertical;
  }

  .mono {
    font-family: var(--font-mono);
    font-size: 12px;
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

  .eq-button.primary {
    border-color: transparent;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .eq-button:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .file input {
    display: none;
  }
</style>
