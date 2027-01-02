<!-- Settings › System: window, startup, notifications, global shortcuts, links opened by the app. -->
<script lang="ts">
  import { commands, type CloseAction } from "../../lib/ipc";
  import { setCloseAction, setGlobalShortcuts, setUiToggle, ui } from "../../lib/stores/ui.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import GlobalShortcutsList from "../../components/GlobalShortcutsList.svelte";
  import { fail, type SettingsState } from "./state.svelte";
  import SettingSwitch from "../../components/SettingSwitch.svelte";
  import RadioGroup from "../../components/RadioGroup.svelte";

  let { s }: { s: SettingsState } = $props();

  // Android (gitea#24): no window, launch at startup or global shortcuts (desktop settings).
  const desktop = $derived(!platform.mobile);

  const CLOSE_ACTIONS: CloseAction[] = ["quit", "tray"];

  const autostart = $derived(s.autostart);
  const autostartBusy = $derived(s.autostartBusy);
  const globalShortcutsAvailable = $derived(s.globalShortcutsAvailable);
  const links = $derived(s.links);

  function openLinkSettings() {
    commands.openLinkSettings().catch(fail);
  }

  async function toggleGlobalShortcuts() {
    try {
      const current = ui.settings.globalShortcuts;
      await setGlobalShortcuts({ ...current, enabled: !current.enabled });
    } catch (e) {
      fail(e);
    }
  }

  async function chooseCloseAction(action: CloseAction) {
    if (action === ui.settings.closeAction) return;
    try {
      await setCloseAction(action);
    } catch (e) {
      fail(e);
    }
  }
</script>

{#if desktop}
  <div class="group">
    <h2>{t.settings.window}</h2>
    <p class="hint">{t.settings.closeActionHint}</p>
    <RadioGroup
      options={CLOSE_ACTIONS}
      value={ui.settings.closeAction}
      label={t.settings.closeAction}
      text={(action) => t.settings.closeActions[action]}
      onchange={(action) => chooseCloseAction(action)}
    />
    <p class="note">{t.settings.closeActionNotes[ui.settings.closeAction]}</p>
  </div>

  <div class="group">
    <h2>{t.settings.startup}</h2>
    <SettingSwitch
      label={t.settings.autostart}
      hint={t.settings.autostartHint}
      on={autostart === true}
      disabled={autostart === null || autostartBusy}
      onclick={s.toggleAutostart}
    />
  </div>
{/if}

<!-- gitea#435: notification of new releases from followed artists, off by default. -->
<div class="group">
  <h2>{t.settings.notifications}</h2>
  <SettingSwitch
    label={t.settings.releaseNotifications}
    hint={desktop ? t.settings.releaseNotificationsHint : t.settings.releaseNotificationsHintMobile}
    on={ui.settings.releaseNotifications}
    onclick={() =>
      setUiToggle("releaseNotifications", !ui.settings.releaseNotifications).catch(fail)}
  />
</div>

<!-- gitea#413: global shortcuts, active outside the window (desktop only). -->
{#if desktop && globalShortcutsAvailable}
  <div class="group global-shortcuts-group">
    <h2>{t.settings.globalShortcuts}</h2>
    <SettingSwitch
      label={t.settings.globalShortcutsEnable}
      hint={t.settings.globalShortcutsHint}
      on={ui.settings.globalShortcuts.enabled}
      onclick={toggleGlobalShortcuts}
    />
    {#if ui.settings.globalShortcuts.enabled}
      <GlobalShortcutsList />
    {/if}
  </div>
{/if}

<!-- gitea#203: tapped https://tidal.com/… links, to give to the app on Android 12+. -->
{#if links}
  <div class="group">
    <h2>{t.settings.tidalLinks}</h2>
    <div class="setting-row tidal-links">
      <span class="text">
        <span class="setting-label">{t.settings.tidalLinksLabel}</span>
        <span class="hint">
          {links.enabled ? t.settings.tidalLinksOn : t.settings.tidalLinksOff}
        </span>
      </span>
      <button class="update-check" onclick={openLinkSettings}>
        {links.enabled ? t.settings.tidalLinksChange : t.settings.tidalLinksEnable}
      </button>
    </div>
  </div>
{/if}

<style>
  .group {
    margin: 0 10px 28px;
  }

  h2 {
    margin: 0 0 4px;
    font-size: 17px;
  }

  .hint {
    margin: 0 0 14px;
    max-width: 640px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .note {
    margin: 12px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    max-width: 640px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .setting-row .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .setting-row .setting-label {
    font-weight: 500;
  }

  .setting-row .hint {
    margin: 0;
    font-size: 12px;
  }

  .update-check {
    flex-shrink: 0;
    padding: 6px 14px;
    border: 1px solid var(--border) !important;
    border-radius: 999px;
    font-weight: 600;
    background: var(--control-bg, none);
  }

  .update-check:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row,
  :global([data-theme="studio"]) .update-check {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
  }

  :global([data-theme="atelier"]) .setting-row {
    background: transparent;
  }
</style>
