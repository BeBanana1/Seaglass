<!-- The current track is a suggestion (#379, #476): nobody put it in the list. Same icon as the button
     that turns suggestions on. A badge above the title in "Now playing"; the icon alone in front of
     the artists where the room is short. Nothing while another track plays. -->
<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { suggestionPlaying } from "../lib/suggestions";
  import Icon from "./Icon.svelte";

  let { badge = false, size = 12 }: { badge?: boolean; size?: number } = $props();
</script>

{#if suggestionPlaying()}
  {#if badge}
    <span class="suggestion-badge">
      <Icon name="sparkle" size={13} filled />{t.player.suggestion}
    </span>
  {:else}
    <span
      class="suggestion-mark"
      role="img"
      title={t.player.suggestion}
      aria-label={t.player.suggestion}
    >
      <Icon name="sparkle" {size} filled />
    </span>
  {/if}
{/if}

<style>
  /* Filled: its contrast is that of the play button, whatever the cover behind it. */
  .suggestion-badge {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 5px;
    padding: 3px 10px 3px 8px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .suggestion-mark {
    display: inline-block;
    margin-right: 5px;
    vertical-align: -1px;
    color: var(--accent-text);
  }

  /* Centered column of the credits (`hotel.css`). */
  :global([data-theme="hotel"]) .suggestion-badge {
    align-self: center;
  }
</style>
