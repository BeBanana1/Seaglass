<!-- Jam host controls (gitea#288), collapsed by default so as not to clutter a small
     screen: play / pause and guest volume cap (gitea#449), vote to skip (gitea#433), suspended adds,
     albums, per-guest limit, guest list with kick. `.setting-row`, `.setting-switch`,
     `.cache-sizes` and `.update-check` classes reused from Settings: themes already style them. -->
<script lang="ts">
  import type { JamRules, JamStatus } from "../lib/ipc";
  import { SaveQueue, type Change } from "../lib/saveQueue";
  import { setJamAddsOpen, setJamGuestBanned, setJamRules } from "../lib/stores/jam.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { t } from "../lib/i18n.svelte";

  let { status }: { status: JamStatus } = $props();

  /** Suggested limits; `null` = no limit. */
  const LIMITS: (number | null)[] = [null, 1, 2, 3, 5, 10];
  /** Suggested guest volume caps (gitea#449), on the player's 0–100 scale. */
  const VOLUME_CAPS = [50, 60, 70, 80, 90, 100];
  /** Votes that skip a track (gitea#433), between 2 and 10 on the Rust side. */
  const SKIP_THRESHOLDS = [2, 3, 4, 5, 7, 10];

  /** Mounted twice at once: Settings › Connections under the Jam window (#540). */
  const uid = $props.id();

  let open = $state(false);

  async function run(action: () => Promise<void>) {
    try {
      await action();
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    }
  }

  // The rules are saved as a whole: one save at a time, each starting from the last one asked for
  // (#428). The Jam may end meanwhile, and its status with it.
  const rules: SaveQueue<JamRules> = new SaveQueue(
    (next) => run(() => setJamRules(next)),
    () => status?.rules ?? rules.latest,
  );
  $effect.pre(() => rules.received(status.rules));

  const setRule = (change: Change<JamRules>) => void rules.save(change);
</script>

<div class="jam-host">
  <button
    class="update-check jam-host-toggle"
    aria-expanded={open}
    aria-controls="{uid}-body"
    onclick={() => (open = !open)}
  >
    <span class="chevron" class:open aria-hidden="true">›</span>
    {t.jam.host.toggle}
  </button>

  {#if open}
    <div id="{uid}-body" class="jam-host-body">
      {#snippet toggle(label: string, hint: string, on: boolean, flip: () => void)}
        <div class="setting-row jam-toggle">
          <span class="text">
            <span class="setting-label">{label}</span>
            <span class="hint">{hint}</span>
          </span>
          <button
            class="setting-switch"
            class:on
            role="switch"
            aria-checked={on}
            aria-label={label}
            onclick={flip}
          >
            <span class="knob"></span>
          </button>
        </div>
      {/snippet}

      {@render toggle(t.jam.host.addsOpen, t.jam.host.addsOpenHint, status.addsOpen, () =>
        run(() => setJamAddsOpen(!status.addsOpen)),
      )}
      {@render toggle(t.jam.host.albums, t.jam.host.albumsHint, status.rules.albums, () =>
        setRule((r) => ({ albums: !r.albums })),
      )}
      {@render toggle(
        t.jam.guestControls,
        t.jam.guestControlsHint,
        status.rules.guestControls,
        () => setRule((r) => ({ guestControls: !r.guestControls })),
      )}
      {@render toggle(
        t.jam.host.guestVolume,
        t.jam.host.guestVolumeHint,
        status.rules.guestVolume,
        () => setRule((r) => ({ guestVolume: !r.guestVolume })),
      )}

      {#if status.rules.guestVolume}
        <div class="setting-row jam-limit">
          <span class="text">
            <span class="setting-label" id="{uid}-volume">{t.jam.host.guestVolumeMax}</span>
            <span class="hint">{t.jam.host.guestVolumeMaxHint}</span>
          </span>
          <div class="cache-sizes jam-limits" role="radiogroup" aria-labelledby="{uid}-volume">
            {#each VOLUME_CAPS as cap (cap)}
              <button
                class="cache-size jam-limit-choice"
                class:selected={status.rules.guestVolumeMax === cap}
                role="radio"
                aria-checked={status.rules.guestVolumeMax === cap}
                onclick={() => setRule({ guestVolumeMax: cap })}
              >
                {cap}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {@render toggle(t.jam.host.skipVote, t.jam.host.skipVoteHint, status.rules.skipVote, () =>
        setRule((r) => ({ skipVote: !r.skipVote })),
      )}

      {#if status.rules.skipVote}
        <div class="setting-row jam-limit">
          <span class="text">
            <span class="setting-label" id="{uid}-skip">{t.jam.host.skipVotes}</span>
            <span class="hint">{t.jam.host.skipVotesHint}</span>
          </span>
          <div class="cache-sizes jam-limits" role="radiogroup" aria-labelledby="{uid}-skip">
            {#each SKIP_THRESHOLDS as n (n)}
              <button
                class="cache-size jam-limit-choice"
                class:selected={status.rules.skipVotes === n}
                role="radio"
                aria-checked={status.rules.skipVotes === n}
                onclick={() => setRule({ skipVotes: n })}
              >
                {n}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <div class="setting-row jam-limit">
        <span class="text">
          <span class="setting-label" id="{uid}-limit">{t.jam.host.maxPending}</span>
          <span class="hint">{t.jam.host.maxPendingHint}</span>
        </span>
        <div class="cache-sizes jam-limits" role="radiogroup" aria-labelledby="{uid}-limit">
          {#each LIMITS as limit (limit)}
            <button
              class="cache-size jam-limit-choice"
              class:selected={status.rules.maxPending === limit}
              role="radio"
              aria-checked={status.rules.maxPending === limit}
              aria-label={limit === null ? t.jam.host.unlimited : undefined}
              title={limit === null ? t.jam.host.unlimited : undefined}
              onclick={() => setRule({ maxPending: limit })}
            >
              <!-- "∞": the six choices fit on one phone row. -->
              {limit ?? "∞"}
            </button>
          {/each}
        </div>
      </div>

      <div class="setting-row jam-guests">
        <span class="setting-label">{t.jam.host.guests}</span>
        {#if status.members.length === 0}
          <p class="hint">{t.jam.host.noGuests}</p>
        {:else}
          <ul class="jam-guest-list">
            {#each status.members as guest (guest.id)}
              <li class="jam-guest" class:banned={guest.banned}>
                <span class="text">
                  <span class="jam-guest-name">{guest.name ?? t.jam.host.anonymous}</span>
                  <span class="hint">
                    {t.jam.host.added(guest.added)}{guest.banned ? ` · ${t.jam.host.banned}` : ""}
                  </span>
                </span>
                <button
                  class="update-check"
                  onclick={() => run(() => setJamGuestBanned(guest.id, !guest.banned))}
                >
                  {guest.banned ? t.jam.host.unban : t.jam.host.ban}
                </button>
              </li>
            {/each}
          </ul>
          <p class="hint">{t.jam.host.banHint}</p>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .jam-host {
    margin-top: 8px;
    max-width: 640px;
  }

  .jam-host-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .chevron {
    display: inline-block;
    transition: transform var(--motion-fast);
  }

  .chevron.open {
    transform: rotate(90deg);
  }

  .jam-host-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 8px;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px 24px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
  }

  .setting-row.jam-toggle {
    flex-wrap: nowrap;
  }

  .setting-row.jam-guests {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .setting-label {
    font-weight: 500;
  }

  /* Switch reused from Settings: the themes already style it by its class name. */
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

  /* Picker reused from the cache size in Settings, which wraps on a phone. */
  .cache-sizes {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
  }

  /* Tighter than in Settings: the six choices fit on one phone row. */
  .cache-size {
    min-width: 32px;
    padding: 6px 10px;
    border-radius: var(--radius-pill);
    font-family: var(--font-mono);
    font-size: 13px;
    color: var(--text-muted);
  }

  .cache-size:hover:not(:disabled) {
    color: var(--text);
    background: var(--bg-hover);
  }

  .cache-size.selected {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .cache-size.selected:hover:not(:disabled) {
    color: var(--accent-contrast);
    background: var(--accent-strong);
  }

  .update-check {
    flex-shrink: 0;
    padding: 6px 14px;
    border: 1px solid var(--border) !important;
    border-radius: 999px;
    font-weight: 600;
    background: var(--control-bg, none);
  }

  .update-check:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .jam-guest-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .jam-guest {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .jam-guest-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .jam-guest.banned .jam-guest-name {
    color: var(--text-muted);
    text-decoration: line-through;
  }

  /* Studio: sharp corners. Atelier: barely rounded corners, no background. */
  :global([data-theme="studio"]) .setting-row,
  :global([data-theme="studio"]) .update-check {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .setting-row {
    border-radius: 2px;
    background: transparent;
  }
</style>
