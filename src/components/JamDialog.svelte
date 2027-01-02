<!-- Jam (gitea#25) quick access: window opened from "Now playing" (`.jam-open` button),
     same content as Settings › Connections (JamPanel). Opened by `openJamDialog`. -->
<script lang="ts">
  import { closeJamDialog, jam } from "../lib/stores/jam.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import JamPanel from "./JamPanel.svelte";
  import { modal } from "../lib/modal";

  let dialog = $state<HTMLDivElement>();

  $effect(() => {
    if (jam.dialogOpen) requestAnimationFrame(() => dialog?.focus());
  });
</script>

{#if jam.dialogOpen}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="jam-backdrop" onclick={(e) => e.target === e.currentTarget && closeJamDialog()}>
    <div
      class="jam-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="jam-dialog-title"
      use:modal={closeJamDialog}
      tabindex="-1"
      bind:this={dialog}
    >
      <!-- Not a `header`: a second banner for screen readers (#540). -->
      <div class="head">
        <div class="heading">
          <h3 id="jam-dialog-title" class="display">{t.jam.title}</h3>
          <p class="sub">{t.jam.hint}</p>
        </div>
        <button class="close" onclick={closeJamDialog} aria-label={t.common.close}>
          <Icon name="close" />
        </button>
      </div>
      <div class="body">
        <JamPanel />
      </div>
    </div>
  </div>
{/if}

<style>
  .jam-backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: grid;
    /* The height of the window, not of the content: the dialog's `max-height` is a share
       of it (#576). */
    grid-template-rows: minmax(0, 1fr);
    place-items: center;
    padding: 24px;
    background: rgb(0 0 0 / 0.45);
  }

  .jam-dialog {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: min(560px, 100%);
    max-height: min(720px, 100%);
    padding: 18px;
    border: var(--dialog-border);
    border-radius: var(--dialog-radius);
    color: var(--text);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--dialog-shadow);
  }

  .jam-dialog:focus {
    outline: none;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .heading {
    flex: 1;
    min-width: 0;
  }

  h3 {
    margin: 0;
    font-size: 20px;
  }

  .sub {
    margin: 4px 0 0;
    font-size: 13px;
    color: var(--text-muted);
  }

  .close {
    display: grid;
    place-items: center;
    padding: 6px;
    border-radius: 999px;
    color: var(--text-muted);
  }

  .close:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .body {
    overflow-y: auto;
    min-height: 0;
  }

  /* Phone: the window takes the full width, above the system bars. */
  :global(:root[data-platform="android"]) .jam-backdrop {
    padding: calc(var(--safe-top, 0px) + 12px) 12px calc(var(--safe-bottom, 0px) + 12px);
  }
</style>
