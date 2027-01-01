<script lang="ts">
  // Blind test (gitea#434): game settings, current round, reveal and score. The game (draw,
  // answer matching, score) is run by the backend: this page shows `blind-test` and sends the
  // answers.
  import { commands, type BlindMode, type BlindRoundResult } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import { blindTest, roundChoice } from "../lib/stores/blindTest.svelte";
  import { pushToast } from "../lib/stores/toasts.svelte";
  import { jam } from "../lib/stores/jam.svelte";
  import Icon from "../components/Icon.svelte";
  import BlindTestSetup from "./blindTest/BlindTestSetup.svelte";
  import BlindTestRound from "./blindTest/BlindTestRound.svelte";
  import BlindTestReveal from "./blindTest/BlindTestReveal.svelte";
  import BlindTestSummary from "./blindTest/BlindTestSummary.svelte";

  let mode = $state<BlindMode>("typing");
  let rounds = $state(10);
  /** Together, through the Jam (gitea#441). */
  let withJam = $state(true);
  let hostPlays = $state(true);
  let busy = $state(false);

  const view = $derived(blindTest.view);
  const pool = $derived(blindTest.pool);
  const result = $derived<BlindRoundResult | null>(
    view?.phase === "revealed" ? (view.results.at(-1) ?? null) : null,
  );
  const hostPlaying = $derived(!view || view.party.hostPlays);
  const jamRunning = $derived(!!jam.status);

  async function run(action: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await action();
    } catch (e) {
      pushToast({ level: "error", message: String(e) });
    } finally {
      busy = false;
    }
  }

  /** New game; "Play again" reuses the mode and round count of the last one. */
  function start(again = false) {
    if (!pool) return;
    if (again && view) {
      mode = view.mode;
      rounds = view.rounds;
      withJam = view.party.jam;
      hostPlays = view.party.hostPlays;
    }
    const count = Math.min(roundChoice(rounds, pool.trackIds.length), pool.trackIds.length);
    const together = withJam && jamRunning;
    run(() =>
      commands.blindTestStart(
        pool.trackIds,
        mode,
        count,
        pool.title,
        together,
        together ? hostPlays : true,
      ),
    );
  }
</script>

<section class="blind-test">
  <header>
    <span class="eyebrow"><Icon name="game" size={14} /> {t.blindTest.title}</span>
    <h1>{view?.title || pool?.title || t.blindTest.title}</h1>
    {#if view}
      <div class="stats">
        <span>{t.blindTest.round(view.round, view.rounds)}</span>
        {#if hostPlaying}<span class="score">
            {t.blindTest.score(view.score, view.maxScore)}
          </span>{/if}
        {#if hostPlaying && view.streak > 1}<span class="streak">
            {t.blindTest.streak(view.streak)}
          </span>{/if}
        <button class="quit" onclick={() => run(() => commands.blindTestQuit())}>
          {t.blindTest.quit}
        </button>
      </div>
    {/if}
  </header>

  {#if !view}
    {#if pool}
      <BlindTestSetup
        {pool}
        {jamRunning}
        {busy}
        bind:mode
        bind:rounds
        bind:withJam
        bind:hostPlays
        onstart={() => start()}
      />
    {:else}
      <p class="hint">{t.blindTest.noPool}</p>
    {/if}
  {:else if view.phase === "guess"}
    <BlindTestRound {view} {busy} onrun={run} />
  {:else if view.phase === "revealed" && result}
    <BlindTestReveal {view} {result} {busy} onrun={run} />
  {:else if view.phase === "finished"}
    <BlindTestSummary
      {view}
      canPlayAgain={!!pool}
      {busy}
      onagain={() => start(true)}
      onquit={() => run(() => commands.blindTestQuit())}
    />
  {/if}
</section>

<style>
  section {
    padding: 24px;
    max-width: 760px;
    margin: 0 auto;
  }

  header {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 24px;
  }

  .eyebrow {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  h1 {
    margin: 0;
    font-size: 30px;
    font-weight: 700;
    line-height: 1.15;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    color: var(--text-muted);
  }

  .score {
    color: var(--text);
    font-weight: 600;
  }

  .streak {
    color: var(--accent-text);
    font-weight: 600;
  }

  .quit {
    margin-left: auto;
    font-size: 13px;
    color: var(--text-muted);
  }

  .quit:hover {
    color: var(--text);
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.5;
  }
</style>
