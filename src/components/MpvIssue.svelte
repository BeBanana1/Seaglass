<!-- Persistent banner when mpv is not running (gitea#92, gitea#261). Read from `player-state` rather than
     received as a toast: a launch failure comes before the webview listens to events.
     No close button: as long as mpv is not running, nothing can be played. -->
<script lang="ts">
  import { player } from "../lib/stores/player.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  const issue = $derived(player.state.mpvIssue);
  const text = $derived(
    issue === "cpuUnsupported"
      ? { title: t.player.mpvCpu, hint: t.player.mpvCpuHint }
      : issue === "missing"
        ? { title: t.player.mpvMissing, hint: t.player.mpvMissingHint }
        : { title: t.player.mpvStopped, hint: t.player.mpvStoppedHint },
  );
</script>

{#if issue}
  <div class="mpv-issue" role="alert">
    <span class="mpv-issue-icon"><Icon name="info" size={18} /></span>
    <span class="text">
      <span class="mpv-issue-title">{text.title}</span>
      <span class="mpv-issue-hint">{text.hint}</span>
    </span>
  </div>
{/if}

<style>
  .mpv-issue {
    position: absolute;
    bottom: calc(100% + 10px + var(--lyrics-room));
    left: 18px;
    z-index: 6;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    max-width: min(620px, calc(100% - 36px));
    padding: 10px 14px;
    border: 1px solid color-mix(in srgb, var(--danger) 55%, var(--border));
    border-radius: var(--popover-radius);
    background: var(--dialog-bg);
    box-shadow: var(--popover-shadow);
    font-size: 13px;
  }

  .mpv-issue-icon {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    color: var(--danger);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .mpv-issue-title {
    font-family: var(--meta-family);
    font-weight: 600;
    color: var(--danger);
  }

  .mpv-issue-hint {
    color: var(--text-muted);
    line-height: 1.4;
  }

  :global([data-theme="studio"]) .mpv-issue,
  :global([data-theme="atelier"]) .mpv-issue {
    border-radius: 0;
  }
</style>
