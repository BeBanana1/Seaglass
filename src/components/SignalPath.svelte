<script lang="ts">
  // Audio chain: what the service sends → what the engine decodes (mpv, or Media3 on
  // Android) → what goes to the system output.
  import { player } from "../lib/stores/player.svelte";
  import {
    cacheLabel,
    engineName,
    formatStream,
    gainLabel,
    kbps,
    khz,
    outputFormat,
    signalVerdict,
    softwareGain,
    volumeLabel,
    type SignalStage,
  } from "../lib/format";
  import { t } from "../lib/i18n.svelte";

  let {
    compact = false,
    dense = false,
  }: {
    /** Badge only. */
    compact?: boolean;
    /** Full chain tightened onto one line (player bar, #512). */
    dense?: boolean;
  } = $props();

  const s = $derived(player.state);
  /** Format actually written to the output (gitea#245), otherwise the decoding one (Android). */
  const sink = $derived(s.deviceFormat ?? s.output);
  const verdict = $derived(
    signalVerdict(s.stream, sink, s.volume, s.normalization, s.exclusive, s.equalizer, s.output),
  );
  const mode = $derived(s.exclusive ? t.player.exclusive : t.player.shared);

  interface SubPart {
    prefix?: string;
    text: string;
    mono: boolean;
  }

  /** Subtitle of the engine node: output format, and any DSP/gain applied. In the card, mono only on
   *  numbers and formats, sans on labels and names. */
  const decodeParts = $derived.by<SubPart[]>(() => {
    const parts: SubPart[] = [
      {
        text: s.output ? outputFormat(s.output.format) : "—",
        mono: !!s.output && s.output.format !== "offload",
      },
    ];
    if (s.normalization !== null) {
      parts.push({ prefix: "RG ", text: gainLabel(s.normalization), mono: true });
    }
    if (s.equalizer !== null) {
      parts.push({ text: t.player.equalizerShort(s.equalizer), mono: false });
    }
    if (softwareGain(s.volume)) {
      parts.push({
        prefix: t.player.volumeShort(""),
        text: volumeLabel(s.volume),
        mono: !s.volume.muted,
      });
    }
    return parts;
  });
  /** The tightened version drops the parts that do not fit: all of them in the tooltip. */
  const decodeTitle = $derived(decodeParts.map((p) => (p.prefix ?? "") + p.text).join(" · "));

  /** In-memory cache (gitea#453, gitea#498): position reached, or whole track, and the next
   *  preloaded one. Nothing until the engine has received anything. */
  const cacheSub = $derived(s.track ? cacheLabel(s.cached, s.duration) : "");
  /** Stream taken from another hi-res edition of the same recording (gitea#18). */
  const edition = $derived(s.stream?.hiresEdition ?? null);
  const editionHint = $derived(edition ? t.player.editionHint(edition.title) : undefined);

  const sourceKind = $derived.by(() => {
    if (!s.stream) return "";
    return edition
      ? t.player.hiresOtherEdition
      : s.stream.quality === "HI_RES_LOSSLESS"
        ? "Hi-Res"
        : s.stream.codec === "flac"
          ? "Lossless"
          : t.player.lossy;
  });

  /** Device actually opened (gitea#79), as a fallback if the choice is unplugged. */
  const device = $derived(s.outputDevice);
  /** The tightened version keeps "WASAPI · shared": the name goes in the tooltip. */
  const outputSub = $derived(
    [
      (dense ? null : device?.name) ?? s.outputDriver?.toUpperCase() ?? "",
      s.outputDriver ? mode : "",
    ]
      .filter(Boolean)
      .join(" · "),
  );
  const outputTitle = $derived(
    [
      s.outputDriver ? `${s.outputDriver.toUpperCase()} · ${mode}` : "",
      device?.name
        ? device.systemDefault
          ? `${device.name} (${t.player.systemDevice})`
          : device.name
        : "",
      device?.missing ? t.player.deviceFallback(device.missing) : "",
    ]
      .filter(Boolean)
      .join(" — ") || undefined,
  );
  const sourceTitle = $derived(
    [editionHint, s.stream?.bitrate ? t.player.averageBitrate(kbps(s.stream.bitrate)) : ""]
      .filter(Boolean)
      .join(" — ") || undefined,
  );

  type StageState = "clean" | "culprit" | "neutral";
  const STAGE_ORDER: Record<SignalStage, number> = { source: 0, decoding: 1, output: 2 };

  function stageState(stage: SignalStage): StageState {
    if (verdict.tone === "ok") return "clean";
    if (verdict.tone === "idle" || !verdict.stage) return "neutral";
    const current = STAGE_ORDER[stage];
    const culprit = STAGE_ORDER[verdict.stage];
    if (current < culprit) return "clean";
    if (current === culprit) return "culprit";
    return "neutral";
  }

  function wireState(index: 1 | 2): StageState {
    if (verdict.tone === "ok") return "clean";
    if (verdict.tone === "idle" || !verdict.stage) return "neutral";
    if (index === 1) return verdict.stage === "source" ? "culprit" : "clean";
    return verdict.stage === "source" ? "neutral" : "culprit";
  }
</script>

{#if compact}
  <span
    class="chip {verdict.tone}"
    title="{verdict.label} — {verdict.detail}{editionHint ? ` — ${editionHint}` : ''}"
  >
    <span class="dot"></span>
    {s.stream ? formatStream(s.stream) : "—"}
  </span>
{:else if dense}
  <div class="path dense {verdict.tone}">
    <div class="node source" title={sourceTitle}>
      <span class="label">{t.player.source}</span>
      <span class="value mono">{s.stream ? formatStream(s.stream) : "—"}</span>
      <!-- Average bitrate from the manifest (gitea#3, #443). Hardly wider than the format above it:
           it only goes without room when "other edition" comes before it. -->
      <span class="sub parts" class:whole={!edition}>
        <span>{sourceKind}</span>
        {#if s.stream?.bitrate}<span>{" · "}{kbps(s.stream.bitrate)}</span>{/if}
      </span>
    </div>
    <span class="wire" aria-hidden="true"></span>
    <div class="node" title={decodeTitle}>
      <span class="label">{t.player.decoding}</span>
      <span class="value mono">{engineName()}</span>
      <span class="sub parts">
        {#each decodeParts as part, i (i)}
          <span>{i > 0 ? " · " : ""}{part.prefix ?? ""}{part.text}</span>
        {/each}
      </span>
    </div>
    <span class="wire" aria-hidden="true"></span>
    <div class="node" title={outputTitle}>
      <span class="label">{t.player.output}</span>
      <span class="value mono">{sink ? `${khz(sink.samplerate)} kHz` : "—"}</span>
      <span class="sub output-device" class:device-fallback={!!device?.missing}>{outputSub}</span>
    </div>
    <div class="verdict" title={verdict.detail}>
      <span class="dot"></span>{verdict.label}
    </div>
  </div>
{:else}
  <div class="path {verdict.tone}">
    <div class="verdict-row">
      <div class="verdict" title={verdict.detail}>
        <span class="dot"></span>{verdict.label}
      </div>
      {#if verdict.reason}
        <span class="reason" class:mono={verdict.reasonMono}>{verdict.reason}</span>
      {/if}
    </div>
    <div class="stages">
      <div class="node source {stageState('source')}" title={sourceTitle}>
        <span class="stage-dot" aria-hidden="true"></span>
        <div class="stage-body">
          <div class="stage-head">
            <span class="label">{t.player.source}</span>
            <span class="value mono">{s.stream ? formatStream(s.stream) : "—"}</span>
          </div>
          <span class="sub">
            {#if sourceKind}
              {sourceKind}{#if s.stream?.bitrate}{" · "}<span class="mono">
                  {kbps(s.stream.bitrate)}
                </span>{/if}
            {/if}
          </span>
        </div>
      </div>
      <span class="wire wire-1 {wireState(1)}" aria-hidden="true"></span>
      <div class="node decoding {stageState('decoding')}">
        <span class="stage-dot" aria-hidden="true"></span>
        <div class="stage-body">
          <div class="stage-head">
            <span class="label">{t.player.decoding}</span>
            <span class="value">{engineName()}</span>
          </div>
          <span class="sub">
            {#each decodeParts as part, i (i)}
              {#if i > 0}{" · "}{/if}{#if part.prefix}{part.prefix}{/if}<span
                class:mono={part.mono}
              >
                {part.text}
              </span>
            {/each}
          </span>
          {#if cacheSub}
            <span class="cache" title={t.player.cacheHint}>
              <span class="cache-part">{cacheSub}</span>
              {#if s.nextReady}{" "}<span class="cache-part">· {t.player.nextReady}</span>{/if}
            </span>
          {/if}
        </div>
      </div>
      <span class="wire wire-2 {wireState(2)}" aria-hidden="true"></span>
      <div class="node output {stageState('output')}" title={outputTitle}>
        <span class="stage-dot" aria-hidden="true"></span>
        <div class="stage-body">
          <div class="stage-head">
            <span class="label">{t.player.output}</span>
            <span class="value mono">{sink ? `${khz(sink.samplerate)} kHz` : "—"}</span>
          </div>
          <span class="sub output-device" class:device-fallback={!!device?.missing}>
            {outputSub}
          </span>
        </div>
      </div>
    </div>
    {#if edition}
      <p class="hires-edition" title={t.player.hiresEditionHint}>
        {t.player.hiresEdition} <span class="hires-edition-album">{edition.title}</span>
      </p>
    {/if}
  </div>
{/if}

<style>
  .ok {
    --tone: var(--ok);
  }
  .warn {
    --tone: var(--warn);
  }
  .lossy {
    --tone: var(--danger);
  }
  .idle {
    --tone: var(--text-muted);
  }

  .dot,
  .stage-dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--tone);
    box-shadow: 0 0 8px var(--tone);
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-family: var(--font-mono);
    font-size: 11px;
    white-space: nowrap;
  }

  .path:not(.dense) {
    container-type: inline-size;
  }

  .path {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .verdict-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .reason {
    font-size: 12px;
    color: var(--text-muted);
  }

  .stages {
    display: grid;
    grid-template-columns:
      minmax(0, 1fr) minmax(16px, 32px) minmax(0, 1fr) minmax(16px, 32px)
      minmax(0, 1fr);
    align-items: start;
    gap: 0 10px;
  }

  .stages .node {
    --stage-tone: var(--text-muted);
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    column-gap: 7px;
    min-width: 0;
  }

  .stages .node.clean {
    --stage-tone: var(--ok);
  }

  .stages .node.culprit {
    --stage-tone: var(--tone);
  }

  .stage-dot {
    margin-top: 3px;
    background: var(--stage-tone);
    box-shadow: none;
  }

  .stages .node.culprit .stage-dot {
    box-shadow: 0 0 8px var(--stage-tone);
  }

  .stages .node.culprit .value {
    color: var(--stage-tone);
    font-weight: 600;
  }

  .stage-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .stage-head {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .node {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .label {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .value {
    font-size: 13px;
  }

  .sub {
    min-height: 1em;
    font-size: 11px;
    color: var(--text-muted);
  }

  .cache {
    margin-top: 2px;
    font-size: 10px;
    color: var(--text-muted);
  }

  .cache-part {
    display: inline-block;
    white-space: nowrap;
  }

  /* Windows device name, often long ("Speakers (… USB Audio)"). */
  .output-device {
    max-width: 100%;
    overflow-wrap: break-word;
  }

  .device-fallback {
    color: var(--warn);
  }

  .wire {
    --stage-tone: var(--border);
    --wire-edge: var(--border);
    --wire-dir: 90deg;
    flex: 1;
    min-width: 18px;
    max-width: 60px;
    height: 2px;
    background: linear-gradient(
      var(--wire-dir),
      var(--wire-edge),
      var(--stage-tone),
      var(--wire-edge)
    );
    background-size: 200% 100%;
    animation: flow 2.4s steps(24) infinite;
  }

  /* The signal only flows during playback (#539): each step repaints the panel's blur. */
  :global(:root:not([data-playing="true"])) :is(.wire, .stages .wire) {
    animation-play-state: paused;
  }

  :global([data-theme="seaglass"]) .stages .wire {
    --wire-edge: color-mix(in oklab, var(--album) 40%, var(--border));
  }

  .stages .wire {
    width: 100%;
    min-width: 0;
    max-width: none;
    margin-top: 22px;
  }

  .stages .wire.clean {
    --stage-tone: var(--ok);
  }

  .stages .wire.culprit {
    --stage-tone: var(--tone);
  }

  .stages .wire:not(.clean):not(.culprit) {
    background: var(--wire-edge);
    animation: none;
  }

  .verdict {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border: 1px solid color-mix(in oklab, var(--tone) 50%, transparent);
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    color: var(--tone);
    background: color-mix(in oklab, var(--tone) 10%, transparent);
  }

  /* Full-width line under the chain: edition actually played (gitea#18). */
  .hires-edition {
    margin: 0;
    font-family: var(--meta-family);
    font-size: 12px;
    color: var(--text-muted);
  }

  .hires-edition-album {
    font-weight: 600;
    color: var(--tone);
  }

  .dense {
    flex-direction: row;
    align-items: center;
    flex-wrap: nowrap;
    gap: 8px;
  }

  /* Never narrower than its texts, which would run over the next node: the player bar gives the
     chain the room it needs (`minmax(min-content, …)`). The source gives way first. */
  .dense .node {
    min-width: min-content;
  }

  .dense .source {
    flex-shrink: 1000;
  }

  .dense .wire {
    --stage-tone: var(--tone);
    min-width: 10px;
    max-width: 24px;
  }

  .dense .value {
    font-size: 12px;
    white-space: nowrap;
  }

  .dense .sub {
    height: 1.5em;
    line-height: 1.5;
    white-space: nowrap;
  }

  /* One line, whose last parts wrap out of sight when there is no room for them. */
  .dense .parts {
    display: flex;
    flex-wrap: wrap;
    overflow: hidden;
  }

  .dense .parts.whole {
    flex-wrap: nowrap;
  }

  .dense .parts > span {
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }

  .dense .output-device {
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dense .verdict {
    margin-left: auto;
    padding: 0;
    border: none;
    background: none;
    font-size: 0;
  }

  @container (max-width: 420px) {
    .stages {
      grid-template-columns: 14px minmax(0, 1fr);
      column-gap: 12px;
      row-gap: 0;
    }

    .stages .node {
      grid-column: 1 / -1;
      grid-template-columns: 14px minmax(0, 1fr);
      column-gap: 12px;
      padding-bottom: 14px;
    }

    .stages .node.source {
      grid-row: 1;
    }

    .stages .node.decoding {
      grid-row: 2;
    }

    .stages .node.output {
      grid-row: 3;
      padding-bottom: 0;
    }

    .stage-dot {
      grid-column: 1;
      justify-self: center;
      align-self: start;
      margin-top: 5px;
      position: relative;
      z-index: 1;
    }

    .stage-body {
      grid-column: 2;
    }

    .stage-head {
      flex-direction: row;
      align-items: baseline;
      justify-content: space-between;
      gap: 8px;
    }

    .stage-head .value {
      text-align: right;
    }

    .stages .wire {
      --wire-dir: 180deg;
      grid-column: 1;
      justify-self: center;
      align-self: stretch;
      width: 2px;
      height: auto;
      margin-top: 12px;
      margin-bottom: -5px;
      background-size: 100% 200%;
      animation: flow-y 2.4s steps(24) infinite;
    }

    .stages .wire-1 {
      grid-row: 1;
    }

    .stages .wire-2 {
      grid-row: 2;
    }

    .stages .wire:not(.clean):not(.culprit) {
      background: var(--wire-edge);
      animation: none;
    }

    .output-device {
      white-space: normal;
    }
  }

  /* Android (gitea#146, gitea#158): the signal does not flow (animated `background-position` repaints
     the element on every frame). */
  :global(:root[data-platform="android"]) :is(.wire, .stages .wire) {
    animation: none;
  }

  @keyframes flow {
    to {
      background-position: -200% 0;
    }
  }

  @keyframes flow-y {
    to {
      background-position: 0 -200%;
    }
  }

  :global([data-theme="studio"]) .chip,
  :global([data-theme="studio"]) .verdict {
    border-radius: 0;
  }

  :global([data-theme="atelier"]) .dot,
  :global([data-theme="atelier"]) .stage-dot {
    box-shadow: none;
  }
</style>
