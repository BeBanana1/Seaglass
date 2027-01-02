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
  import SettingSwitch from "../../components/SettingSwitch.svelte";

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
    <SettingSwitch
      label={t.settings.discordPresence}
      hint={t.settings.discordHint}
      on={ui.settings.discord}
      onclick={toggleDiscord}
    />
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
  <SettingSwitch
    label={t.jam.enable}
    hint={t.jam.enableHint}
    on={ui.settings.jam}
    onclick={() => setJamEnabled(!ui.settings.jam).catch(fail)}
  />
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
</style>
