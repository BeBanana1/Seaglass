<script lang="ts">
  // Update downloaded and verified by the backend: we offer it, never impose it.
  // "Later" lets the backend install it when the app closes. On Android, nothing
  // is downloaded in advance (mobile data): "Download and install" does it, then
  // Android shows its install dialog. If Android refuses the update (#367), this prompt,
  // still open behind the dialog, says why.
  import { onMount } from "svelte";
  import { commands, events, type UpdateInfo, type UpdateRefusal } from "../lib/ipc";
  import { player } from "../lib/stores/player.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { num, t } from "../lib/i18n.svelte";
  import { platform } from "../lib/platform.svelte";

  /** `covered`: a full screen view is open, whose focus trap the keyboard could not leave. The prompt
   *  waits for it to close, like "What's new" (#540). */
  let { covered = false }: { covered?: boolean } = $props();

  let update = $state<UpdateInfo | null>(null);
  let dismissed = $state(false);
  let installing = $state(false);
  let refusal = $state<UpdateRefusal | null>(null);

  onMount(() => {
    const unlisten: (() => void)[] = [];
    let mounted = true;
    // Unmounted before the listener was in place (#271): removed as soon as it is.
    const keep = (u: () => void) => void (mounted ? unlisten.push(u) : u());
    events
      .onUpdateReady((u) => {
        update = u;
        dismissed = false;
        // Offered again, or a newer version: an earlier refusal no longer applies.
        refusal = null;
      })
      .then(keep);
    events
      .onUpdateRefused((reason) => {
        refusal = reason;
        dismissed = false;
      })
      .then(keep);
    commands.updateStatus().then(
      (u) => mounted && (update ??= u),
      () => {},
    );
    return () => {
      mounted = false;
      unlisten.forEach((u) => u());
    };
  });

  const playing = $derived(player.playing);
  const mobile = $derived(platform.mobile);
  /** Trying again is not enough: the phone's settings have to change first. */
  const needsGuide = $derived(refusal === "unverified" || refusal === "blocked");
  const sizeMb = $derived(
    update?.size ? num(update.size / 1e6, { maximumFractionDigits: 0 }) : null,
  );

  async function install() {
    installing = true;
    refusal = null;
    try {
      await commands.installUpdate();
      // Android: the system install dialog is open, the app will be replaced.
      if (mobile) installing = false;
    } catch (e) {
      installing = false;
      pushToast({ level: "error", message: String(e) });
    }
  }

  async function openGuide() {
    try {
      await commands.openProjectPage("androidVerification");
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }
</script>

{#if update && !dismissed && !covered}
  <div class="prompt" class:mobile role="alertdialog" aria-labelledby="update-title">
    <span class="label">{mobile ? t.settings.update.available : t.settings.update.ready}</span>
    <h3 id="update-title" class="display">Seaglass {update.version}</h3>
    <p class="sub">{t.settings.update.current(update.currentVersion)}</p>
    {#if refusal}
      <p class="refused" role="alert">{t.settings.update.refused[refusal]}</p>
    {:else}
      {#if update.notes}<pre class="notes">{update.notes}</pre>{/if}
      {#if playing}<p class="sub">{t.settings.update.playbackStops}</p>{/if}
    {/if}
    <div class="actions">
      {#if needsGuide}
        <button class="primary" onclick={openGuide}>{t.settings.update.guide}</button>
      {/if}
      <button class={needsGuide ? "later" : "primary"} onclick={install} disabled={installing}>
        {#if mobile}
          {installing ? t.settings.update.downloading : t.settings.update.download(sizeMb)}
        {:else}
          {installing ? t.settings.update.installing : t.settings.update.install}
        {/if}
      </button>
      <button
        class="later"
        onclick={() => (dismissed = true)}
        title={mobile ? undefined : t.settings.update.laterHint}
      >
        {t.settings.update.later}
      </button>
    </div>
  </div>
{/if}

<style>
  .prompt {
    position: fixed;
    left: 20px;
    bottom: calc(var(--player-height) + 24px + var(--lyrics-room));
    z-index: 55;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: min(360px, calc(100vw - 40px));
    padding: 18px;
    border: var(--dialog-border);
    border-radius: var(--dialog-radius);
    color: var(--text);
    background: var(--dialog-surface);
    backdrop-filter: var(--dialog-blur);
    box-shadow: var(--dialog-shadow);
  }

  /* Above the mini-player and the bottom navigation. */
  .prompt.mobile {
    right: 12px;
    left: 12px;
    bottom: calc(var(--safe-bottom) + 136px);
    width: auto;
  }

  h3 {
    margin: 0;
    font-size: 20px;
  }

  .sub {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .notes {
    max-height: 140px;
    margin: 4px 0;
    overflow: auto;
    font: inherit;
    font-size: 13px;
    white-space: pre-wrap;
  }

  .refused {
    margin: 4px 0;
    font-size: 13px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }

  .actions button {
    padding: 7px 14px;
    border-radius: 999px;
    font-weight: 600;
  }

  .primary {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .primary:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .later {
    border: 1px solid var(--border) !important;
  }

  .later:hover {
    background: var(--bg-hover);
  }
</style>
