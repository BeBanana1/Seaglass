<script lang="ts">
  // Active guessing round of a blind test (gitea#434): disc progress, typing or choices, Jam reveal.
  import { tick } from "svelte";
  import { commands, type BlindAnswer, type BlindTestView } from "../../lib/ipc";
  import { t } from "../../lib/i18n.svelte";
  import { followPosition, player } from "../../lib/stores/player.svelte";
  import Icon from "../../components/Icon.svelte";
  import BlindScoreboard from "../../components/BlindScoreboard.svelte";

  let {
    view,
    busy,
    onrun,
  }: {
    view: BlindTestView;
    busy: boolean;
    onrun: (action: () => Promise<unknown>) => void;
  } = $props();

  /** Seconds before the automatic reveal (together). */
  let revealIn = $state(0);
  let text = $state("");
  let input = $state<HTMLInputElement | null>(null);
  /** Clip progress, from 0 to 1, interpolated between two `player-state`. */
  let clip = $state(0);

  /** Clip not started by the engine yet (gitea#445): the ring waits at the start. */
  const clipLoading = $derived(player.state.loading || !view.clipPlaying);
  const clipOver = $derived(!clipLoading && clip >= 1 && player.state.paused);
  /** Clip playing: the `?` pulses. Not `player.advancing`, which flickers with buffering and
   *  restarted the animation (gitea#501). */
  const clipRunning = $derived(!clipLoading && !clipOver && !player.state.paused);
  const multi = $derived(view.party.jam);
  const hostPlaying = $derived(view.party.hostPlays);
  /** The host can still answer this round. */
  const hostCanAnswer = $derived(hostPlaying && !view.players.find((p) => p.host)?.answered);

  function answer(a: BlindAnswer) {
    onrun(() => commands.blindTestAnswer(a));
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (text.trim()) answer({ kind: "text", text });
  }

  // New round: input cleared and focused.
  let lastRoundShown = 0;
  $effect(() => {
    const round = view.round;
    if (round && round !== lastRoundShown) {
      lastRoundShown = round;
      text = "";
      tick().then(() => input?.focus());
    } else if (!round) lastRoundShown = 0;
  });

  // Countdown to the automatic reveal, together.
  $effect(() => {
    const at = view.revealAt;
    if (!at) {
      revealIn = 0;
      return;
    }
    const update = () => (revealIn = Math.max(0, Math.ceil((at - Date.now()) / 1000)));
    update();
    const timer = setInterval(update, 1000);
    return () => clearInterval(timer);
  });

  // Clip bar and ring: position interpolated like the progress bar. On Android, 30 updates per
  // second rather than 4: a 15 s clip moves the ring ~35 px/s, which 4 Hz turns into steps (gitea#501).
  $effect(() => {
    const { clipStart, clipLength } = view;
    if (clipLoading) {
      clip = 0;
      return;
    }
    return followPosition(
      (p) => (clip = Math.min(1, Math.max(0, (p - clipStart) / clipLength))),
      30,
    );
  });
</script>

<div class="round">
  <div class="disc" class:spinning={clipRunning} style:--clip={clip}>
    <span class="mystery">?</span>
  </div>
  <p class="status" aria-live="polite">
    {clipLoading ? t.blindTest.loading : clipOver ? t.blindTest.clipOver : t.blindTest.listening}
  </p>
  <div class="clip-bar" aria-hidden="true"><span style:width="{clip * 100}%"></span></div>
  <button class="secondary" disabled={busy} onclick={() => onrun(() => commands.blindTestReplay())}>
    <Icon name="repeat" size={16} />
    {t.blindTest.replay}
  </button>

  {#if !hostCanAnswer}
    <p class="status">{hostPlaying ? t.blindTest.waiting : t.blindTest.hosting}</p>
  {:else if view.mode === "typing"}
    <form class="answer" onsubmit={submit}>
      <input
        bind:this={input}
        bind:value={text}
        type="text"
        autocomplete="off"
        spellcheck="false"
        maxlength="200"
        placeholder={t.blindTest.placeholder}
        aria-label={t.blindTest.placeholder}
      />
      <button class="primary" type="submit" disabled={busy || !text.trim()}>
        {t.blindTest.answer}
      </button>
    </form>
  {:else}
    <div class="choices">
      {#each view.choices as choice, i (i)}
        <button class="choice" disabled={busy} onclick={() => answer({ kind: "choice", index: i })}>
          <span class="choice-title">{choice.title}</span>
          <span class="choice-artist">{choice.artist}</span>
        </button>
      {/each}
    </div>
  {/if}
  {#if hostCanAnswer}
    <button class="link pass" disabled={busy} onclick={() => answer({ kind: "pass" })}>
      {t.blindTest.pass}
    </button>
  {/if}
  {#if multi}
    <button class="primary" disabled={busy} onclick={() => onrun(() => commands.blindTestReveal())}>
      {t.blindTest.reveal}
    </button>
    {#if revealIn > 0}<p class="hint small">{t.blindTest.revealIn(revealIn)}</p>{/if}
    <BlindScoreboard players={view.players} showAnswered />
  {/if}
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

  .primary,
  .secondary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 18px;
    border-radius: var(--radius-pill);
    font-weight: 600;
    clip-path: var(--control-clip);
  }

  .primary {
    color: var(--accent-contrast);
    background: var(--accent);
  }

  .primary:hover:not(:disabled) {
    background: var(--accent-strong);
  }

  .primary:disabled {
    opacity: 0.5;
  }

  .secondary {
    border: 1px solid var(--border);
  }

  .secondary:hover {
    background: var(--bg-hover);
  }

  .round :global(.blind-scoreboard) {
    max-width: 480px;
    margin-top: 12px;
    text-align: left;
  }

  .round {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    text-align: center;
  }

  /* Hidden disc: the ring follows the clip progress. */
  .disc {
    position: relative;
    display: grid;
    place-items: center;
    width: 168px;
    height: 168px;
    border-radius: 50%;
    background:
      radial-gradient(circle, var(--bg-raised) 0 58%, transparent 59%),
      conic-gradient(var(--accent) calc(var(--clip) * 360deg), var(--bg-hover) 0);
    box-shadow: var(--shadow-cover, 0 8px 24px rgb(0 0 0 / 0.4));
  }

  .mystery {
    font-size: 64px;
    font-weight: 700;
    color: var(--text-muted);
  }

  .disc.spinning .mystery {
    animation: pulse 1.6s steps(16) infinite;
  }

  @keyframes pulse {
    50% {
      transform: scale(1.08);
      color: var(--accent);
    }
  }

  .status {
    margin: 0;
    min-height: 1.4em;
    color: var(--text-muted);
  }

  .clip-bar {
    width: min(320px, 100%);
    height: 4px;
    border-radius: 2px;
    background: var(--bg-hover);
    overflow: hidden;
  }

  .clip-bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .answer {
    display: flex;
    gap: 8px;
    width: min(520px, 100%);
    margin-top: 8px;
  }

  .answer input {
    flex: 1;
    min-width: 0;
    padding: 10px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    background: var(--bg-raised);
    color: var(--text);
    font: inherit;
  }

  .answer input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .choices {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    width: min(620px, 100%);
    margin-top: 8px;
  }

  .choice {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 12px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-card, 10px);
    text-align: left;
  }

  .choice:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--bg-hover);
  }

  .choice-title {
    font-weight: 600;
  }

  .choice-artist {
    font-size: 13px;
    color: var(--text-muted);
  }

  .choice-title,
  .choice-artist {
    max-width: 100%;
    overflow: hidden;
  }

  /* Title on 2 lines at most: in a narrow column (Android), a single line cut long titles
     until they were unreadable (gitea#446). */
  .choice-title {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow-wrap: anywhere;
  }

  .choice-artist {
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link {
    color: var(--text-muted);
    text-decoration: underline;
  }

  .link:hover {
    color: var(--text);
  }

  /* Android: smaller disc, so the four choices fit on screen. */
  :global(:root[data-platform="android"]) .disc {
    width: 128px;
    height: 128px;
  }

  :global(:root[data-platform="android"]) .mystery {
    font-size: 48px;
  }

  /* No looping decoration on Android (#277): the ring already shows the clip running. */
  :global(:root[data-platform="android"]) .disc.spinning .mystery {
    animation: none;
  }

  :global(:root[data-platform="android"]) .choices {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }

  :global(:root[data-platform="android"]) .choice {
    padding: 10px 14px;
  }
</style>
