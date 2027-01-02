<!-- Suggested tracks mixed into the list (#379), shuffled or not (#438): the player bar and "Now
     playing". The tooltip says when the choice is for this album, mix or radio only (#475).
     Outlined when off, solid when on, like the sleep timer: with a grey accent, the color alone
     read backwards (#509). -->
<script lang="ts">
  import { player } from "../lib/stores/player.svelte";
  import { suggestionsLabel, toggleSuggestions } from "../lib/suggestions";
  import Icon from "./Icon.svelte";

  let { size = 18 }: { size?: number } = $props();

  const suggestions = $derived(player.state.suggestions);
  const label = $derived(suggestionsLabel(player.state));
</script>

<button
  class="suggestions"
  class:on={suggestions}
  onclick={toggleSuggestions}
  aria-pressed={suggestions}
  title={label}
  aria-label={label}
>
  <Icon name="sparkle" {size} filled={suggestions} />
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
    color: var(--accent-text);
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
</style>
