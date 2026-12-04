<script lang="ts">
  // Action row in "Now playing": like, playlist, radio, info, menu, Jam, handoff, sleep timer.
  import { untrack } from "svelte";
  import { commands, type Track } from "../../lib/ipc";
  import { fullTitle, signalVerdict } from "../../lib/format";
  import { copyCard } from "../../lib/shareCard";
  import { t } from "../../lib/i18n.svelte";
  import { platform } from "../../lib/platform.svelte";
  import { trackMenu } from "../../lib/trackMenu";
  import { player } from "../../lib/stores/player.svelte";
  import { pushToast } from "../../lib/stores/toasts.svelte";
  import { go } from "../../lib/stores/nav.svelte";
  import { openPlaylistPicker } from "../../lib/stores/playlistPicker.svelte";
  import { openTrackInfo } from "../../lib/stores/trackInfo.svelte";
  import { jam, jamAvailable, openJamDialog } from "../../lib/stores/jam.svelte";
  import {
    handoff,
    loadLinkedComputer,
    pullHere,
    pushToComputer,
  } from "../../lib/stores/handoff.svelte";
  import { closeMenu, menu, openMenu } from "../../lib/stores/menu.svelte";
  import Icon from "../../components/Icon.svelte";
  import LikeButton from "../../components/LikeButton.svelte";
  import SleepTimer from "../../components/SleepTimer.svelte";

  let { track }: { track: Track } = $props();

  let moreButton = $state<HTMLButtonElement | null>(null);
  let handoffButton = $state<HTMLButtonElement>();

  // #414: handoff with the linked computer (Android).
  $effect(() => {
    if (platform.mobile) untrack(loadLinkedComputer);
  });

  function toggleHandoff() {
    if (!handoffButton) return;
    if (menu.open?.from === handoffButton) return closeMenu();
    const rect = handoffButton.getBoundingClientRect();
    openMenu({
      x: rect.left,
      y: rect.bottom + 4,
      entries: [
        { label: t.handoff.pull, icon: "devices", action: pullHere },
        { label: t.handoff.push, icon: "devices", action: pushToComputer },
      ],
      from: handoffButton,
    });
  }

  /** "Now playing" card as a PNG in the clipboard (#518), with the format actually played. */
  async function shareImage(current: Track) {
    const s = player.state;
    const verdict = signalVerdict(
      s.stream,
      s.deviceFormat ?? s.output,
      s.volume,
      s.normalization,
      s.exclusive,
      s.equalizer,
    );
    try {
      await copyCard(current, s.stream, verdict);
      pushToast({ level: "info", message: t.menu.imageCopied });
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  function toggleMore(current: Track) {
    if (!moreButton) return;
    if (menu.open?.from === moreButton) return closeMenu();
    const rect = moreButton.getBoundingClientRect();
    const entries = trackMenu(current, {
      queueable: false,
      // The blocked track (or the blocked artist's) is the one playing: skip it.
      onBlocked: () =>
        commands.next().catch((e) => pushToast({ level: "error", message: String(e) })),
      // Desktop only for now: Android has no outgoing share sheet yet (#518).
      onShareImage: platform.mobile ? undefined : () => shareImage(current),
    });
    openMenu({ x: rect.left, y: rect.bottom + 4, entries, from: moreButton });
  }
</script>

<div class="now-actions">
  <LikeButton {track} size={20} />
  <button
    class="now-add"
    onclick={() => openPlaylistPicker({ trackIds: [track.id], label: fullTitle(track) })}
    title={t.views.header.addToPlaylist}
    aria-label={t.views.header.addToPlaylist}
  >
    <Icon name="playlistAdd" size={20} />
  </button>
  <button
    class="now-add"
    onclick={() => go({ name: "radio", seed: "track", id: track.id })}
    title={t.menu.trackRadio}
    aria-label={t.menu.trackRadio}
  >
    <Icon name="radio" size={20} />
  </button>
  <button
    class="now-add"
    onclick={() => openTrackInfo(track)}
    title={t.menu.trackInfo}
    aria-label={t.menu.trackInfo}
  >
    <Icon name="info" size={20} />
  </button>
  <!-- #334: menu of the current track (blocking included); blocking skips to the next. -->
  <button
    class="now-add"
    bind:this={moreButton}
    onclick={() => toggleMore(track)}
    title={t.views.row.more}
    aria-label={t.views.row.more}
    aria-haspopup="menu"
  >
    <Icon name="more" size={20} />
  </button>
  <!-- #25: quick access to the Jam, lit while it runs. -->
  {#if jamAvailable(!platform.mobile)}
    <button
      class="now-add jam-open"
      class:active={!!jam.status}
      onclick={openJamDialog}
      title={jam.status ? t.jam.openRunning : t.jam.open}
      aria-label={jam.status ? t.jam.openRunning : t.jam.open}
    >
      <Icon name="jam" size={20} />
    </button>
  {/if}
  {#if platform.mobile && handoff.linked}
    <button
      class="now-add handoff-open"
      bind:this={handoffButton}
      disabled={handoff.busy}
      onclick={toggleHandoff}
      title={t.handoff.menu}
      aria-label={t.handoff.menu}
      aria-haspopup="menu"
    >
      <Icon name="devices" size={20} />
    </button>
  {/if}
  <SleepTimer size={20} />
</div>

<style>
  .now-actions {
    display: flex;
    gap: 6px;
    margin-left: -4px;
  }

  .now-add {
    display: grid;
    place-items: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
  }

  .jam-open.active {
    color: var(--accent);
  }

  .now-add:hover {
    color: var(--text);
  }
</style>
