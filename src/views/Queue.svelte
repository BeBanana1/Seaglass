<script lang="ts">
  import QueueList from "../components/QueueList.svelte";
  import { t } from "../lib/i18n.svelte";
  import { ui } from "../lib/stores/ui.svelte";
  import { familyOf } from "../lib/themes";
</script>

<aside>
  <!-- Grand hotel (gitea#339): the queue is titled "Programme". -->
  <h2>{familyOf(ui.settings.theme) === "hotel" ? t.player.queueHotel : t.player.queue}</h2>
  <QueueList />
</aside>

<style>
  aside {
    height: 100%;
    overflow: auto;
    /* Its last rows can be scrolled above the lyrics (#474). */
    padding: 16px 12px calc(16px + var(--caption-end, 0px));
    border-left: 1px solid var(--border);
    background: var(--bg);
  }

  h2 {
    margin: 0 8px 12px;
    font-size: 15px;
    font-weight: 600;
  }
</style>
