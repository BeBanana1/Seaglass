<!-- Suggested tracks mixed into the list (#379), shuffled or not (#438): the player bar and "Now
     playing". Greyed out where the list takes none, but still reachable, to say why. -->
<script lang="ts">
  import { player } from "../lib/stores/player.svelte";
  import { suggestionsLabel, toggleSuggestions } from "../lib/suggestions";
  import Icon from "./Icon.svelte";

  let { size = 18 }: { size?: number } = $props();

  const suggestions = $derived(player.state.suggestions);
  const label = $derived(suggestionsLabel(suggestions));
</script>

<button
  class="suggestions"
  class:on={suggestions}
  aria-disabled={suggestions === null}
  onclick={toggleSuggestions}
  title={label}
  aria-label={label}
>
  <Icon name="sparkle" {size} />
</button>

<style>
  .suggestions {
    position: relative;
    display: grid;
    place-items: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
  }

  .suggestions:hover {
    color: var(--text);
  }

  .suggestions.on {
    color: var(--accent);
  }

  /* Same mark as shuffle and repeat (`Transport.svelte`): not the color alone. */
  .suggestions.on::after {
    content: "";
    position: absolute;
    bottom: -4px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: currentColor;
  }

  .suggestions[aria-disabled="true"] {
    color: var(--text-muted);
    opacity: 0.35;
    cursor: default;
  }
</style>
