<script lang="ts">
  // Bookmark button on "Save for later" track rows (#249), mounted only when `laterButton` is set.
  import type { TrackId } from "../lib/ipc";
  import { isLaterPending, isSavedForLater, toggleLater } from "../lib/stores/later.svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let { trackId }: { trackId: TrackId } = $props();

  const target = $derived({ kind: "track" as const, id: trackId });
  const saved = $derived(isSavedForLater(target));
</script>

<!-- Heart classes (`like-button liked`): same place, always visible and same
     styling in every theme as the filled heart of liked tracks. -->
<button
  class="like-button later-row"
  class:liked={saved}
  class:pending={isLaterPending(target)}
  onclick={(e) => {
    e.stopPropagation();
    toggleLater(target);
  }}
  ondblclick={(e) => e.stopPropagation()}
  aria-pressed={saved}
  title={saved ? t.menu.removeFromLater : t.menu.saveForLater}
  aria-label={saved ? t.menu.removeFromLater : t.menu.saveForLater}
>
  <Icon name={saved ? "bookmarkFilled" : "bookmark"} size={16} />
</button>

<style>
  .later-row {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
  }

  .later-row:hover {
    color: var(--text);
    background: var(--border);
  }

  .later-row.liked {
    color: var(--accent);
  }

  /* Outweigh TrackRow's (0,4,0) opacity: 1 rules (hover, menu-open, .like-button.liked, Android). */
  :global(.row .actions) .later-row.pending {
    opacity: 0.5;
    cursor: progress;
  }

  :global(:root[data-platform="android"]) .later-row {
    padding: 8px;
  }
</style>
