<!-- Sending listens to Last.fm (#154): desktop browser authorization (`auth.getToken` →
     browser → `auth.getSession`), connected account, pending scrobbles, removal. The session key
     is never read back by the UI. `.setting-row` and `.update-check` classes reused from
     Settings: the themes already style them. -->
<script lang="ts">
  import { commands, type LastFmStatus } from "../lib/ipc";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";

  let status = $state<LastFmStatus | null>(null);
  let busy = $state(false);
  let busyKind = $state<"start" | "finish" | "other" | null>(null);

  function fail(e: unknown) {
    pushToast({ level: "error", message: String(e) });
  }

  $effect(() => {
    let closed = false;
    commands.lastfmStatus().then(
      (s) => !closed && (status = s),
      (e) => !closed && fail(e),
    );
    return () => (closed = true);
  });

  async function run(
    kind: "start" | "finish" | "other",
    action: () => Promise<LastFmStatus>,
    done?: string,
  ) {
    if (busy) return;
    busy = true;
    busyKind = kind;
    try {
      status = await action();
      if (done) pushToast({ level: "info", message: done });
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
      busyKind = null;
    }
  }

  const startAuth = () => run("start", () => commands.lastfmAuthStart());
  const finishAuth = () => run("finish", () => commands.lastfmAuthFinish(), t.settings.lastfm.done);
  const cancelAuth = () => run("other", () => commands.lastfmAuthCancel());
  const disconnect = () => run("other", () => commands.lastfmDisconnect());

  async function copyLink() {
    if (!status?.authUrl) return;
    try {
      await navigator.clipboard.writeText(status.authUrl);
      pushToast({ level: "info", message: t.settings.lastfm.linkCopied });
    } catch (e) {
      fail(e);
    }
  }
</script>

{#if status}
  <div class="setting-row lastfm">
    {#if status.user !== null}
      <p class="hint status" class:warn={status.refused || status.stopped} role="status">
        {status.refused
          ? t.settings.lastfm.refused
          : status.stopped
            ? t.settings.lastfm.stopped
            : t.settings.lastfm.connected(status.user)}
      </p>
      {#if status.pending > 0}
        <p class="hint">{t.settings.lastfm.pending(status.pending)}</p>
      {/if}
    {/if}

    {#if status.authUrl !== null}
      <p class="hint" role="status">{t.settings.lastfm.pendingAuth}</p>
      <div class="actions">
        <button class="update-check" onclick={finishAuth} disabled={busy}>
          {busy && busyKind === "finish" ? t.settings.lastfm.finishing : t.settings.lastfm.finish}
        </button>
        <button class="update-check" onclick={copyLink} disabled={busy}>
          {t.settings.lastfm.copyLink}
        </button>
        <button class="update-check" onclick={cancelAuth} disabled={busy}>
          {t.settings.lastfm.cancel}
        </button>
      </div>
    {:else if status.user === null || status.refused}
      <div class="actions">
        <button class="update-check" onclick={startAuth} disabled={busy}>
          {busy && busyKind === "start"
            ? t.settings.lastfm.starting
            : status.refused
              ? t.settings.lastfm.reconnect
              : t.settings.lastfm.connect}
        </button>
      </div>
    {/if}

    {#if status.user !== null && status.authUrl === null}
      <div class="actions">
        <button class="update-check" onclick={disconnect} disabled={busy}>
          {t.settings.lastfm.disconnect}
        </button>
        <span class="hint">{t.settings.lastfm.disconnectHint}</span>
      </div>
    {/if}
  </div>
{/if}

<style>
  .setting-row {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
    max-width: 640px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .status {
    color: var(--accent-text);
  }

  .status.warn {
    color: var(--warn, var(--text-muted));
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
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

  .update-check:disabled {
    opacity: 0.6;
    cursor: default;
  }

  /* Studio: sharp corners. */
  :global([data-theme="studio"]) .setting-row,
  :global([data-theme="studio"]) .update-check {
    border-radius: 0;
  }
</style>
