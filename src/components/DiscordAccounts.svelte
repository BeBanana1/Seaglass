<!-- Discord accounts that show the presence (#498), in Settings › Connections. Offered from two
     accounts on: with one, the switch of the presence is enough. `.setting-row` and
     `.setting-switch` classes reused from Settings: the themes already style them. -->
<script lang="ts">
  import { commands, events, type DiscordAccount } from "../lib/ipc";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";
  import Switch from "./Switch.svelte";

  let accounts = $state<DiscordAccount[]>([]);

  function fail(e: unknown) {
    pushToast({ level: "error", message: String(e) });
  }

  /** The username, unless it only repeats the name shown. */
  function handle({ name, username }: DiscordAccount) {
    return username.toLowerCase() === name.toLowerCase() ? "" : username;
  }

  // Every change comes by the event: a click, or a Discord started while the page is open.
  $effect(() => {
    let active = true;
    let changed = false;
    const listening = events.onDiscordAccounts((list) => {
      changed = true;
      accounts = list;
    });
    async function load() {
      // Once listening, so that no change falls between the two.
      await listening;
      if (!active) return;
      const list = await commands.discordAccounts();
      // A change since the question is newer than its answer, whichever comes first.
      if (active && !changed) accounts = list;
    }
    load().catch((e) => active && fail(e));
    return () => {
      active = false;
      void listening.then((unlisten) => unlisten());
    };
  });
</script>

{#if accounts.length > 1}
  <h3>{t.settings.discordAccounts}</h3>
  <p class="hint">{t.settings.discordAccountsHint}</p>
  <ul class="discord-accounts">
    {#each accounts as account (account.id)}
      {@const name = account.name || t.settings.discordUnnamed}
      {@const username = handle(account)}
      <li>
        <label class="setting-row">
          <span class="text">
            <span class="setting-label">{name}</span>
            {#if username}
              <span class="hint">{username}</span>
            {/if}
          </span>
          <Switch
            on={account.on}
            label={t.settings.discordAccount(username ? `${name} (${username})` : name)}
            onclick={() => commands.setDiscordAccount(account.id, !account.on).catch(fail)}
          />
        </label>
      </li>
    {/each}
  </ul>
{/if}

<style>
  h3 {
    margin: 16px 0 4px;
    font-size: 14px;
  }

  .hint {
    margin: 0 0 10px;
    max-width: 640px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .discord-accounts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    max-width: 640px;
    padding: 10px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .setting-row .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .setting-row .text > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .setting-row .setting-label {
    font-weight: 500;
  }

  .setting-row .hint {
    margin: 0;
    font-size: 12px;
  }

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
    background: transparent;
  }
</style>
