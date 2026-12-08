<!-- Linked computer (#414), Settings › Application, Android: link by typing the address and the
     remote-control code of the PC, then "Resume here" / "Continue on the computer"
     (also in "Now playing") and synced listening history (#430). `.setting-row`
     and `.update-check` classes reused from Settings: the themes already style them;
     own: `.handoff-link`, `.handoff-input`, `.handoff-buttons`, `.handoff-actions`,
     `.handoff-history`. QR code scan (#115) next to "Link". -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { commands, events } from "../lib/ipc";
  import {
    handoff,
    loadLinkedComputer,
    pullHere,
    pushToComputer,
    syncHistoryNow,
  } from "../lib/stores/handoff.svelte";
  import { openNowPlaying } from "../lib/actions";
  import { go } from "../lib/stores/nav.svelte";
  import { selectComputer } from "../lib/stores/remoteControl.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { setUiToggle, ui } from "../lib/stores/ui.svelte";
  import { t, locale } from "../lib/i18n.svelte";

  const syncedAt = $derived(
    handoff.linked?.syncedAt
      ? new Date(handoff.linked.syncedAt).toLocaleString(locale(), {
          dateStyle: "medium",
          timeStyle: "short",
        })
      : null,
  );

  let text = $state("");
  let linking = $state(false);
  let downloadingScanner = $state(false);
  let downloadPercent = $state<number | null>(null);
  let alive = true;
  let stopDownloadListener: (() => void) | null = null;

  onMount(loadLinkedComputer);

  onDestroy(() => {
    alive = false;
    stopDownloadListener?.();
    stopDownloadListener = null;
    if (downloadingScanner) void commands.cancelQrScan().catch(() => {});
  });

  async function link(e: SubmitEvent) {
    e.preventDefault();
    if (linking || !text.trim()) return;
    linking = true;
    try {
      handoff.linked = await commands.linkComputer(text);
      text = "";
      pushToast({ level: "info", message: t.handoff.linked });
    } catch (err) {
      pushToast({ level: "error", message: String(err) });
    } finally {
      linking = false;
    }
  }

  /** #115, #178: Google's scanner reads the PC's QR code, downloading the module on demand
   *  with progress updates when missing, then Rust links it. */
  async function scan() {
    if (!alive || linking) return;
    linking = true;
    downloadingScanner = false;
    downloadPercent = null;
    try {
      const unlisten = await events.onQrScannerDownload((state) => {
        if (!alive) return;
        downloadingScanner = state.downloading;
        downloadPercent = state.percent;
      });
      if (!alive) {
        unlisten();
        return;
      }
      stopDownloadListener = unlisten;
      const result = await commands.scanComputerLink();
      if (!alive) return;
      if (result.status === "linked") {
        handoff.linked = result.link;
        pushToast({ level: "info", message: t.handoff.linked });
      } else if (result.status === "retryable") {
        pushToast({
          level: "error",
          message: result.message,
          action: () => {
            if (alive) void scan();
            else go({ name: "settings", section: "app" });
          },
          actionLabel: t.handoff.retry,
        });
      }
    } catch (err) {
      if (alive) pushToast({ level: "error", message: String(err) });
    } finally {
      stopDownloadListener?.();
      stopDownloadListener = null;
      linking = false;
      downloadingScanner = false;
      downloadPercent = null;
    }
  }

  async function unlink() {
    try {
      await commands.unlinkComputer();
      handoff.linked = null;
      pushToast({ level: "info", message: t.handoff.unlinked });
    } catch (err) {
      pushToast({ level: "error", message: String(err) });
    }
  }
  async function controlComputer() {
    if (await selectComputer()) openNowPlaying();
  }
</script>

<div class="handoff-panel">
  {#if handoff.linked}
    <div class="setting-row handoff-link">
      <span class="text">
        <span class="setting-label">{t.handoff.linkedTo(handoff.linked.host)}</span>
        <span class="hint">{handoff.linked.online ? t.handoff.online : t.handoff.lanOnly}</span>
      </span>
      <button class="update-check" onclick={unlink}>{t.handoff.unlink}</button>
    </div>
    <div class="setting-row handoff-actions">
      <span class="text">
        <span class="setting-label">{t.handoff.control}</span>
        <span class="hint">{t.handoff.controlHint}</span>
      </span>
      <button class="update-check" onclick={controlComputer}>
        {t.handoff.control}
      </button>
    </div>
    <label class="setting-row handoff-volume-keys">
      <span class="text">
        <span class="setting-label">{t.handoff.volumeKeys}</span>
        <span class="hint">{t.handoff.volumeKeysHint}</span>
      </span>
      <button
        type="button"
        class="setting-switch"
        class:on={ui.settings.remoteVolumeKeys}
        role="switch"
        aria-checked={ui.settings.remoteVolumeKeys}
        aria-label={t.handoff.volumeKeys}
        onclick={() =>
          setUiToggle("remoteVolumeKeys", !ui.settings.remoteVolumeKeys).catch((e) =>
            pushToast({ level: "error", message: String(e) }),
          )}
      >
        <span class="knob"></span>
      </button>
    </label>
    <div class="setting-row handoff-actions">
      <span class="text">
        <span class="setting-label">{t.handoff.pull}</span>
        <span class="hint">{t.handoff.pullHint}</span>
      </span>
      <button class="update-check" disabled={handoff.busy} onclick={pullHere}>
        {t.handoff.pull}
      </button>
    </div>
    <div class="setting-row handoff-actions">
      <span class="text">
        <span class="setting-label">{t.handoff.push}</span>
        <span class="hint">{t.handoff.pushHint}</span>
      </span>
      <button class="update-check" disabled={handoff.busy} onclick={pushToComputer}>
        {t.handoff.push}
      </button>
    </div>
    <div class="setting-row handoff-history">
      <span class="text">
        <span class="setting-label">{t.handoff.history}</span>
        <span class="hint">{syncedAt ? t.handoff.syncedAt(syncedAt) : t.handoff.neverSynced}</span>
        <span class="hint">{t.handoff.historyHint}</span>
      </span>
      <button class="update-check" disabled={handoff.syncing} onclick={syncHistoryNow}>
        {t.handoff.sync}
      </button>
    </div>
  {:else}
    <form class="setting-row handoff-link" onsubmit={link}>
      <label class="text">
        <span class="setting-label">{t.handoff.linkLabel}</span>
        <input
          class="handoff-input"
          type="text"
          inputmode="url"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck="false"
          placeholder={t.handoff.linkPlaceholder}
          bind:value={text}
        />
        <span class="hint">{t.handoff.linkHint}</span>
      </label>
      <div class="handoff-buttons">
        <span class="sr-only" role="status" aria-live="polite">
          {downloadingScanner ? t.handoff.downloadingScanner : ""}
        </span>
        <button class="update-check" type="button" disabled={linking} onclick={scan}>
          {downloadingScanner
            ? downloadPercent !== null
              ? t.handoff.downloadingScannerPct(downloadPercent)
              : t.handoff.downloadingScanner
            : t.handoff.scan}
        </button>
        <button class="update-check" type="submit" disabled={linking || !text.trim()}>
          {t.handoff.link}
        </button>
      </div>
    </form>
  {/if}
</div>

<style>
  .handoff-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 640px;
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px 24px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  /* #205: minimum basis so long action buttons wrap below on phone width instead of
     squeezing the text; short buttons ("Sync", "Unlink") and desktop rows stay side by side. */
  .text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    flex: 1 1 160px;
  }

  .setting-label {
    font-weight: 500;
  }

  .hint {
    font-size: 12px;
    color: var(--text-muted);
  }

  /* Toggle switch row: always stays side by side (40 px switch fits on phone width). */
  .handoff-volume-keys {
    flex-wrap: nowrap;
  }

  .handoff-volume-keys .text {
    flex: 1;
  }

  /* Field over the full width, "Link" below: side by side, the field overflowed onto the
     button at phone width. Reset flex-basis so column flex does not force a vertical height. */
  form.handoff-link {
    flex-direction: column;
    align-items: stretch;
  }

  form.handoff-link .text {
    flex: 1 1 auto;
  }

  .handoff-buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }

  .handoff-input {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font-family: var(--font-mono);
    font-size: 13px;
  }

  .handoff-input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .update-check {
    flex-shrink: 0;
    max-width: 100%;
    padding: 6px 14px;
    border: 1px solid var(--border) !important;
    border-radius: 999px;
    font-weight: 600;
    background: var(--control-bg, none);
  }

  .setting-row > .update-check {
    margin-left: auto;
  }

  .update-check:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .update-check:disabled {
    opacity: 0.6;
  }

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

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row,
  :global([data-theme="studio"]) .setting-switch,
  :global([data-theme="studio"]) .setting-switch .knob,
  :global([data-theme="studio"]) .update-check,
  :global([data-theme="studio"]) .handoff-input {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
    background: transparent;
  }
</style>
