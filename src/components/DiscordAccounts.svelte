<!-- Discord accounts that show the presence (#498), in Settings › Connections. Offered from two
     accounts on: with one, the switch of the presence is enough. `.setting-row` and
     `.setting-switch` classes reused from Settings: the themes already style them. -->
<script lang="ts">
  import { commands, events, type DiscordAccount } from "../lib/ipc";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";

  let accounts = $state<DiscordAccount[]>([]);

  function fail(e: unknown) {
    pushToast({ level: "error", message: String(e) });
  }

  // A Discord started while the page is open adds its account.
  $effect(() => {
    const listening = events.onDiscordAccounts((list) => (accounts = list));
    // Once listening, so that no change falls between the two.
    listening.then(() => commands.discordAccounts()).then((list) => (accounts = list), fail);
    return () => void listening.then((unlisten) => unlisten());
  });

  async function toggle(account: DiscordAccount) {
    try {
      accounts = await commands.setDiscordAccount(account.id, !account.on);
    } catch (e) {
      fail(e);
    }
  }
</script>

{#if accounts.length > 1}
  <h3>{t.settings.discordAccounts}</h3>
  <p class="hint">{t.settings.discordAccountsHint}</p>
  <ul class="discord-accounts">
    {#each accounts as account (account.id)}
      {@const name = account.name || t.settings.discordUnnamed}
      <li>
        <label class="setting-row">
          <span class="text">
            <span class="setting-label">{name}</span>
            {#if account.username.toLowerCase() !== account.name.toLowerCase()}
              <span class="hint">{account.username}</span>
            {/if}
          </span>
          <button
            class="setting-switch"
            class:on={account.on}
            role="switch"
            aria-checked={account.on}
            aria-label={t.settings.discordAccount(name)}
            onclick={() => toggle(account)}
          >
            <span class="knob"></span>
          </button>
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

  .setting-row .setting-label {
    overflow: hidden;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .setting-row .hint {
    margin: 0;
    font-size: 12px;
  }

  .setting-switch {
    position: relative;
    flex-shrink: 0;
    width: 40px;
    height: 22px;
    border-radius: 999px;
    background: var(--bg-hover);
    box-shadow: inset 0 0 0 1px var(--border);
    transition: background var(--motion-fast);
  }

  .setting-switch .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-muted);
    transition:
      transform var(--motion-fast),
      background var(--motion-fast);
  }

  .setting-switch.on {
    background: var(--accent);
  }

  .setting-switch.on .knob {
    transform: translateX(18px);
    background: var(--accent-contrast);
  }

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row,
  :global([data-theme="studio"]) .setting-switch,
  :global([data-theme="studio"]) .setting-switch .knob {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
    background: transparent;
  }
</style>
