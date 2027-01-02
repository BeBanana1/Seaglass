<!-- Settings › Playback, first part: output device, exclusive mode, cache and quality on
     desktop; quality per network on Android. -->
<script lang="ts">
  import type { AudioDevice, CacheSize, HiresUpgrade, MobileQuality } from "../../lib/ipc";
  import { t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import OutputDevicePicker from "../../components/OutputDevicePicker.svelte";
  import type { SettingsState } from "./state.svelte";
  import SettingSwitch from "../../components/SettingSwitch.svelte";
  import RadioGroup from "../../components/RadioGroup.svelte";

  let { s }: { s: SettingsState } = $props();

  // Android (gitea#24): no audio output or cache (mpv settings), quality chosen among TIDAL's
  // tiers (gitea#366).
  const desktop = $derived(!platform.mobile);

  const CACHE_SIZES: CacheSize[] = [32, 64, 128, 256];

  const HIRES_MODES: HiresUpgrade[] = ["auto", "ask", "off"];

  const MOBILE_QUALITIES: MobileQuality[] = ["low", "high", "lossless", "max"];
  type NetworkQualityKey = "wifiQuality" | "cellularQuality";
  const NETWORKS: NetworkQualityKey[] = ["wifiQuality", "cellularQuality"];

  const playback = $derived(s.playback);
  const cacheSize = $derived(playback?.cacheSize ?? null);
  const hiresUpgrade = $derived(playback?.hiresUpgrade ?? null);
  const qualityCap = $derived(s.qualityCap);

  function setCacheSize(size: CacheSize) {
    void s.savePlayback({ cacheSize: size });
  }

  function setAudioDevice(device: AudioDevice | null) {
    void s.savePlayback({ audioDevice: device });
  }

  function setHiresUpgrade(mode: HiresUpgrade) {
    void s.savePlayback({ hiresUpgrade: mode });
  }

  /** Quality of a network (gitea#365): `wifiQuality` (unmetered) or `cellularQuality`. */
  function setNetworkQuality(network: NetworkQualityKey, quality: MobileQuality) {
    void s.savePlayback({ [network]: quality });
  }

  function toggleLowBatteryQuality() {
    void s.savePlayback((p) => ({ lowBatteryQuality: !p.lowBatteryQuality }));
  }

  function toggleExclusive() {
    void s.savePlayback((p) => ({ exclusive: !p.exclusive }));
  }

  function toggleDeviceProfiles() {
    void s.savePlayback((p) => ({ deviceProfiles: !p.deviceProfiles }));
  }

  function togglePauseOnUnplug() {
    void s.savePlayback((p) => ({ pauseOnUnplug: !p.pauseOnUnplug }));
  }
</script>

{#if desktop}
  <div class="group">
    <h2>{t.settings.outputDevice}</h2>
    <p class="hint">{t.settings.outputDeviceHint}</p>
    <OutputDevicePicker
      value={playback ? playback.audioDevice : undefined}
      onchange={setAudioDevice}
    />
    <SettingSwitch
      label={t.settings.pauseOnUnplug}
      hint={t.settings.pauseOnUnplugHint}
      on={playback?.pauseOnUnplug === true}
      disabled={playback === null}
      onclick={togglePauseOnUnplug}
    />
    <SettingSwitch
      label={t.settings.deviceProfiles}
      hint={t.settings.deviceProfilesHint}
      on={playback?.deviceProfiles === true}
      disabled={playback === null}
      onclick={toggleDeviceProfiles}
    />
  </div>
  {#if s.exclusiveSupport !== "unavailable"}
    <div class="group">
      <SettingSwitch
        label={t.settings.exclusive}
        hint={s.exclusiveNeedsDevice ? t.settings.exclusiveNeedsDevice : t.settings.exclusiveHint}
        on={s.exclusive}
        disabled={playback === null || s.exclusiveNeedsDevice}
        onclick={toggleExclusive}
      />
    </div>
  {/if}
  <div class="group">
    <h2>{t.settings.cache}</h2>
    <p class="hint">{t.settings.cacheHint}</p>
    <RadioGroup
      options={CACHE_SIZES}
      value={cacheSize}
      label={t.settings.cacheSize}
      disabled={cacheSize === null}
      text={(size) => t.settings.megabytes(size)}
      onchange={(size) => setCacheSize(size)}
    />
    <p class="note">{t.settings.cacheNote}</p>
  </div>
  <div class="group">
    <h2>{t.settings.quality}</h2>
    <p class="hint">{t.settings.qualityHint}</p>
    <RadioGroup
      options={HIRES_MODES}
      value={hiresUpgrade}
      label={t.settings.hiresEdition}
      disabled={hiresUpgrade === null}
      look="words"
      text={(mode) => t.settings.hiresModes[mode].label}
      onchange={(mode) => setHiresUpgrade(mode)}
    />
    <p class="note">{hiresUpgrade ? t.settings.hiresModes[hiresUpgrade].note : ""}</p>
  </div>
{:else}
  <div class="group">
    <h2>{t.settings.quality}</h2>
    <p class="hint">{t.settings.mobileQualityHint}</p>
    {#each NETWORKS as network (network)}
      <h3 class="network-quality">{t.settings.networks[network]}</h3>
      <RadioGroup
        options={MOBILE_QUALITIES}
        value={playback?.[network]}
        label={t.settings.networks[network]}
        disabled={playback === null}
        look="words"
        text={(quality) => t.settings.mobileQualities[quality].label}
        onchange={(quality) => setNetworkQuality(network, quality)}
      />
      <p class="note">{playback ? t.settings.mobileQualities[playback[network]].note : ""}</p>
    {/each}
    <div class="low-battery-quality">
      <SettingSwitch
        label={t.settings.lowBatteryQuality}
        hint={t.settings.lowBatteryQualityHint}
        on={playback?.lowBatteryQuality === true}
        disabled={playback === null}
        onclick={toggleLowBatteryQuality}
      />
    </div>
    {#if qualityCap}
      <p class="note quality-cap">
        {t.settings.qualityCap(
          t.settings.mobileQualities[qualityCap.quality].label,
          t.settings.mobileQualities[qualityCap.chosen].label,
          qualityCap.reason === "powerSave",
          qualityCap.battery,
        )}
      </p>
    {/if}
    <p class="note">{t.settings.mobileQualityNext}</p>
  </div>
  {#if s.exclusiveSupport === "usbDac"}
    <div class="group">
      <SettingSwitch
        label={t.settings.usbBitPerfect}
        hint={t.settings.usbBitPerfectHint}
        on={playback?.exclusive === true}
        disabled={playback === null}
        onclick={toggleExclusive}
      />
    </div>
  {/if}
{/if}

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

  .note {
    margin: 12px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  /* Quality per network (gitea#365, Android): subtitles of the same section. */
  .network-quality {
    margin: 18px 0 10px;
    font-size: 14px;
    font-weight: 600;
  }

  .network-quality:first-of-type {
    margin-top: 0;
  }

  .low-battery-quality {
    margin-top: 20px;
  }

  /* Battery cap right now (gitea#492): more visible than an ordinary note. */
  .quality-cap {
    color: var(--warn);
  }
</style>
