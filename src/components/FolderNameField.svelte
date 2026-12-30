<!-- Name of a folder typed in its place in the library tree (#469), new or renamed. Enter saves it, so
     does leaving the field, as in a file explorer; Esc gives up. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let {
    name = "",
    onsave,
    onclose,
  }: {
    /** Current name, empty for a new folder. */
    name?: string;
    /** `false` keeps the field, with what was typed. */
    onsave: (name: string) => Promise<boolean>;
    /** `focused`: the field had the focus, which goes with it. */
    onclose: (focused: boolean) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(name);
  let saving = $state(false);
  let input = $state<HTMLInputElement>();
  /** Taking the field away also makes it lose the focus, which must not save. What was asked before
   *  must not close another field, opened since. */
  let closed = false;

  const focused = () => !!input && document.activeElement === input;

  onMount(() => {
    input?.focus();
    input?.select();
    return () => (closed = true);
  });

  function close(hadFocus: boolean) {
    closed = true;
    onclose(hadFocus);
  }

  async function save() {
    const clean = value.trim();
    if (saving || closed) return;
    const hadFocus = focused();
    if (clean && clean !== name) {
      saving = true;
      const saved = await onsave(clean);
      saving = false;
      if (!saved || closed) return;
    }
    // A folder renamed changes place in the list: the field, moved with it, loses the focus.
    close(hadFocus && (focused() || document.activeElement === document.body));
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      close(true);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (value.trim()) void save();
    }
  }
</script>

<div class="folder-name">
  <Icon name="folder" size={14} />
  <input
    type="text"
    maxlength="200"
    placeholder={t.library.folders.newName}
    aria-label={t.library.folders.renameLabel}
    readonly={saving}
    bind:value
    bind:this={input}
    onkeydown={onKeydown}
    onblur={() => !focused() && save()}
  />
</div>

<style>
  .folder-name {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 6px 2px 36px;
    color: var(--text-muted);
  }

  input {
    flex: 1;
    min-width: 0;
    padding: 3px 6px;
    border: 1px solid var(--border);
    border-radius: min(var(--radius), 6px);
    color: var(--text);
    background: var(--bg-raised);
    font: inherit;
    font-size: 13px;
  }

  input:focus-visible {
    outline-offset: -2px;
  }
</style>
