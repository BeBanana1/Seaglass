<script lang="ts">
  // Blind test setup form (gitea#434): mode, round count, and Jam party options.
  import type { BlindMode } from "../../lib/ipc";
  import { t } from "../../lib/i18n.svelte";
  import { roundChoice, roundChoices, type BlindPool } from "../../lib/stores/blindTest.svelte";
  import Icon from "../../components/Icon.svelte";

  let {
    pool,
    jamRunning,
    busy,
    mode = $bindable(),
    rounds = $bindable(),
    withJam = $bindable(),
    hostPlays = $bindable(),
    onstart,
  }: {
    pool: BlindPool;
    jamRunning: boolean;
    busy: boolean;
    mode: BlindMode;
    rounds: number;
    withJam: boolean;
    hostPlays: boolean;
    onstart: () => void;
  } = $props();

  const choices = $derived(roundChoices(pool.trackIds.length));
  const chosen = $derived(roundChoice(rounds, pool.trackIds.length));
</script>

<div class="setup">
  <p class="hint">{t.blindTest.setup(t.common.tracks(pool.trackIds.length), pool.title)}</p>
  <fieldset>
    <legend>{t.blindTest.mode}</legend>
    <div class="segmented">
      <button
        class:on={mode === "typing"}
        aria-pressed={mode === "typing"}
        onclick={() => (mode = "typing")}
      >
        {t.blindTest.typing}
      </button>
      <button
        class:on={mode === "choices"}
        aria-pressed={mode === "choices"}
        onclick={() => (mode = "choices")}
      >
        {t.blindTest.choices}
      </button>
    </div>
    <p class="hint small">
      {mode === "typing" ? t.blindTest.typingHint : t.blindTest.choicesHint}
    </p>
  </fieldset>
  <fieldset>
    <legend>{t.blindTest.rounds}</legend>
    <div class="segmented">
      {#each choices as n (n)}
        <button class:on={chosen === n} aria-pressed={chosen === n} onclick={() => (rounds = n)}>
          {Math.min(n, pool.trackIds.length)}
        </button>
      {/each}
    </div>
  </fieldset>
  {#if jamRunning}
    <fieldset class="together">
      <label class="check">
        <input type="checkbox" bind:checked={withJam} />
        {t.blindTest.withJam}
      </label>
      {#if withJam}
        <label class="check">
          <input type="checkbox" bind:checked={hostPlays} />
          {t.blindTest.hostPlays}
        </label>
        <p class="hint small">{t.blindTest.withJamHint}</p>
      {/if}
    </fieldset>
  {:else}
    <p class="hint small">{t.blindTest.noJam}</p>
  {/if}
  <button class="primary" disabled={busy} onclick={onstart}>
    <Icon name="play" size={16} />
    {t.blindTest.play}
  </button>
  <p class="hint small">{t.blindTest.queueKept}</p>
</div>

<style>
  .hint {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.5;
  }

  .hint.small {
    font-size: 13px;
  }

  .setup {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 20px;
  }

  fieldset {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    border: none;
  }

  legend {
    margin-bottom: 8px;
    font-weight: 600;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .check input {
    accent-color: var(--accent);
  }

  .segmented {
    display: inline-flex;
    align-self: flex-start;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    overflow: hidden;
    clip-path: var(--control-clip);
  }

  .segmented button {
    padding: 8px 16px;
    color: var(--text-muted);
  }

  .segmented button + button {
    border-left: 1px solid var(--border);
  }

  .segmented button.on {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 18px;
    border-radius: var(--radius-pill);
    font-weight: 600;
    clip-path: var(--control-clip);
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .primary:hover:not(:disabled) {
    background: var(--accent-strong);
  }

  .primary:disabled {
    opacity: 0.5;
  }
</style>
