<!-- Settings › Connections: what Seaglass talks to. Discord, listening history services, Jam,
     remote or linked computer, Android Auto, relay. -->
<script lang="ts">
  import { setDiscord, ui } from "../../lib/stores/ui.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import { jam, setJamEnabled } from "../../lib/stores/jam.svelte";
  import DiscordAccounts from "../../components/DiscordAccounts.svelte";
  import JamPanel from "../../components/JamPanel.svelte";
  import RelaySettings from "../../components/RelaySettings.svelte";
  import ListenBrainzSettings from "../../components/ListenBrainzSettings.svelte";
  import LastFmSettings from "../../components/LastFmSettings.svelte";
  import RemotePanel from "../../components/RemotePanel.svelte";
  import LinkedComputerPanel from "../../components/LinkedComputerPanel.svelte";
  import { fail, type SettingsState } from "./state.svelte";

  let { s }: { s: SettingsState } = $props();

  const desktop = $derived(!platform.mobile);

  const discordAvailable = $derived(s.discordAvailable);

  async function toggleDiscord() {
    try {
      await setDiscord(!ui.settings.discord);
    } catch (e) {
      fail(e);
    }
  }
</script>

<!-- gitea#215: Discord presence, offered only if a Discord application is built in. -->
{#if desktop && discordAvailable}
  <div class="group">
    <h2>{t.settings.discord}</h2>
    <label class="setting-row">
      <span class="text">
        <span class="setting-label">{t.settings.discordPresence}</span>
        <span class="hint">{t.settings.discordHint}</span>
      </span>
      <button
        class="setting-switch"
        class:on={ui.settings.discord}
        role="switch"
        aria-checked={ui.settings.discord}
        aria-label={t.settings.discordPresence}
        onclick={toggleDiscord}
      >
        <span class="knob"></span>
      </button>
    </label>
    {#if ui.settings.discord}
      <DiscordAccounts />
    {/if}
  </div>
{/if}

<!-- gitea#431: listens sent to ListenBrainz, desktop and phone. -->
<div class="group">
  <h2>{t.settings.listenbrainz.title}</h2>
  <p class="hint">{t.settings.listenbrainz.hint}</p>
  <ListenBrainzSettings />
</div>

<!-- #154: listens sent to Last.fm, offered only if Last.fm API credentials are built in. -->
{#if s.lastfmAvailable}
  <div class="group">
    <h2>{t.settings.lastfm.title}</h2>
    <p class="hint">{t.settings.lastfm.hint}</p>
    <LastFmSettings />
  </div>
{/if}

<!-- gitea#25: Jam, online through the relay or on the local network (desktop only).
     gitea#452: a switch removes it from the whole app. -->
<div class="group jam">
  <h2>{t.jam.title}</h2>
  <p class="hint">{t.jam.hint}</p>
  <label class="setting-row jam-enable">
    <span class="text">
      <span class="setting-label">{t.jam.enable}</span>
      <span class="hint">{t.jam.enableHint}</span>
    </span>
    <button
      class="setting-switch"
      class:on={ui.settings.jam}
      role="switch"
      aria-checked={ui.settings.jam}
      aria-label={t.jam.enable}
      onclick={() => setJamEnabled(!ui.settings.jam).catch(fail)}
    >
      <span class="knob"></span>
    </button>
  </label>
  {#if ui.settings.jam}
    {#if desktop || jam.onlineAvailable}
      <JamPanel />
    {:else}
      <p class="hint">{t.jam.needsRelay}</p>
    {/if}
  {/if}
</div>

<!-- gitea#336: remote control from a phone, local network, desktop only. -->
{#if desktop}
  <div class="group remote">
    <h2>{t.remote.title}</h2>
    <p class="hint">{t.remote.hint}</p>
    <RemotePanel />
  </div>
{:else}
  <!-- gitea#414: linked computer, to take over or hand back playback (Android). -->
  <div class="group handoff">
    <h2>{t.handoff.title}</h2>
    <p class="hint">{t.handoff.hint}</p>
    <LinkedComputerPanel />
  </div>
{/if}

<!-- #204: Android Auto lists the app only with "Unknown sources" for a sideloaded APK. -->
{#if !desktop}
  <div class="group android-auto">
    <h2>{t.settings.androidAuto}</h2>
    <p class="hint">{t.settings.androidAutoHint}</p>
  </div>
{/if}

<!-- gitea#452: relay of the online Jam and of handoffs, built in or chosen. -->
<div class="group relay">
  <h2>{t.jam.relay.title}</h2>
  <p class="hint">{t.jam.relay.hint}</p>
  <RelaySettings />
</div>

<style>
  .group {
    margin: 0 10px 28px;
  }

  h2 {
    margin: 0 0 4px;
    font-size: 17px;
  }

  .hint {
    margin: 0 0 14px;
    max-width: 640px;
    font-size: 13px;
    color: var(--text-muted);
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    max-width: 640px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .setting-row .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .setting-row .setting-label {
    font-weight: 500;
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
