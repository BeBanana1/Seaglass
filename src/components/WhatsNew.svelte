<!-- What's new after an update (#515): the few highlights worth knowing, not the version log. Opened
     by `App.svelte` once after the update, and from Settings › About and the command palette. -->
<script lang="ts">
  import { actionOffered, runAction } from "../lib/actions";
  import { t } from "../lib/i18n.svelte";
  import { modal } from "../lib/modal";
  import { openSettings } from "../lib/stores/nav.svelte";
  import { closeWhatsNew, shownHighlights, whatsNew } from "../lib/stores/whatsNew.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import ThemePreview from "./ThemePreview.svelte";

  function follow(action: string) {
    closeWhatsNew();
    runAction(action);
  }

  function openChangelog() {
    closeWhatsNew();
    whatsNew.changelogAsked = true;
    openSettings("about");
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="whats-new-backdrop" onclick={(e) => e.target === e.currentTarget && closeWhatsNew()}>
  <div
    class="whats-new"
    role="dialog"
    aria-modal="true"
    aria-labelledby="whats-new-title"
    use:modal={closeWhatsNew}
    tabindex="-1"
  >
    <!-- Not a `header`: a second banner for screen readers. -->
    <div class="head">
      <h3 id="whats-new-title" class="display">{t.whatsNew.title}</h3>
      <button class="close" onclick={closeWhatsNew} aria-label={t.common.close}>
        <Icon name="close" />
      </button>
    </div>
    <ul class="whats-new-list">
      {#each shownHighlights() as highlight, i (i)}
        {@const { action, button } = highlight}
        <li>
          <span class="whats-new-visual" class:themed={highlight.theme}>
            {#if highlight.theme}
              <ThemePreview theme={highlight.theme} />
            {:else if highlight.icon}
              <!-- Every name is checked by `lib/highlights.test.ts`. -->
              <Icon name={highlight.icon as IconName} size={24} />
            {/if}
          </span>
          <div class="whats-new-text">
            <h4>{highlight.title}</h4>
            <p>{highlight.text}</p>
            {#if action && button && actionOffered(action)}
              <button class="whats-new-action" onclick={() => follow(action)}>{button}</button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    <div class="buttons">
      <button class="secondary" onclick={openChangelog}>{t.whatsNew.changelog}</button>
      <button class="primary" onclick={closeWhatsNew}>{t.whatsNew.done}</button>
    </div>
  </div>
</div>

<style>
  .whats-new-backdrop {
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

  .whats-new {
    display: flex;
    flex-direction: column;
    gap: 18px;
    width: min(520px, 100%);
    max-height: min(640px, 100%);
    padding: 20px;
    border: var(--dialog-border);
    border-radius: var(--dialog-radius);
    color: var(--text);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--dialog-shadow);
  }

  .whats-new:focus {
    outline: none;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  h3 {
    margin: 0;
    font-size: 22px;
  }

  .close {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    padding: 6px;
    border-radius: 999px;
    color: var(--text-muted);
  }

  .close:hover {
    color: var(--text);
    background: var(--bg-hover);
  }

  .whats-new-list {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  .whats-new-visual {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: var(--radius);
    color: var(--accent-text);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }

  .whats-new-visual.themed {
    width: 104px;
    height: auto;
    background: none;
  }

  .whats-new-text {
    flex: 1;
    min-width: 0;
  }

  h4 {
    margin: 0 0 4px;
    font-size: 15px;
    font-weight: 600;
  }

  p {
    margin: 0;
    font-size: 14px;
    line-height: 1.5;
    color: var(--text-muted);
  }

  .whats-new-action {
    margin-top: 10px;
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 600;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  .buttons button {
    padding: 8px 16px;
    border-radius: var(--radius-pill);
    font-weight: 600;
  }

  .secondary {
    border: 1px solid var(--border);
    color: var(--text);
  }

  .secondary:hover,
  .whats-new-action:hover {
    background: var(--bg-hover);
  }

  .primary {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  /* Phone: the whole width, between the system bars. */
  :global(:root[data-platform="android"]) .whats-new-backdrop {
    padding: calc(var(--safe-top, 0px) + 12px) 12px calc(var(--safe-bottom, 0px) + 12px);
  }

  :global(:root[data-platform="android"]) .buttons button,
  :global(:root[data-platform="android"]) .whats-new-action {
    min-height: 44px;
  }
</style>
