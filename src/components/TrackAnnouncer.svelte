<script lang="ts">
  // Polite live region reading a change of track the user asked for (#113,
  // `lib/trackAnnounce.svelte.ts`). Mounted once, empty, so that the screen reader already
  // follows it when the first announcement arrives.
  import { trackAnnounce } from "../lib/trackAnnounce.svelte";
</script>

<p class="sr-only" aria-live="polite" aria-atomic="true">{trackAnnounce.text}</p>
