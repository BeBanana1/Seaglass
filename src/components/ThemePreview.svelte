<!-- Thumbnail of a theme (gitea#390), drawn in CSS with the theme's original colors, whatever
     the current theme. `large` in the current theme block, `small` in the gallery, `tiny` among the
     styles of the controls. -->
<script lang="ts">
  import type { Theme } from "../lib/ipc";

  let { theme, size = "small" }: { theme: Theme; size?: "tiny" | "small" | "large" } = $props();
</script>

<span class="preview {theme} {size}" aria-hidden="true">
  <span class="side"></span>
  <span class="main">
    <span class="h"></span><span class="l"></span><span class="l short"></span>
  </span>
  <span class="bar"></span>
</span>

<style>
  .preview {
    display: grid;
    grid-template-columns: 22% 1fr;
    grid-template-rows: 1fr 18%;
    gap: 4px;
    width: 100%;
    padding: 6px;
    border-radius: 6px;
    overflow: hidden;
  }

  /* Sizes before the theme rules, which may change margins and gaps; `tiny` is at the end. */
  .preview.small {
    height: 72px;
  }

  .preview.large {
    height: 132px;
  }

  .small .main {
    gap: 4px;
    padding: 6px;
  }

  .small .h {
    height: 7px;
  }

  .small .l {
    height: 4px;
  }

  .side {
    grid-row: 1;
    border-radius: 4px;
  }

  .main {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px;
    border-radius: 4px;
  }

  .h {
    width: 60%;
    height: 9px;
    border-radius: 2px;
  }

  .l {
    width: 85%;
    height: 5px;
    border-radius: 2px;
    opacity: 0.6;
  }

  .l.short {
    width: 50%;
  }

  .bar {
    grid-column: 1 / -1;
    border-radius: 4px;
  }

  .preview.seaglass {
    background:
      radial-gradient(circle at 20% 20%, #4f95b0, transparent 60%),
      radial-gradient(circle at 80% 90%, #2c5c6b, transparent 60%), #061012;
  }

  .seaglass .side,
  .seaglass .main,
  .seaglass .bar {
    background: rgb(255 255 255 / 0.12);
    border: 1px solid rgb(255 255 255 / 0.12);
  }

  .seaglass .h {
    background: #e9fffa;
  }

  .seaglass .l {
    background: #b8d8d0;
  }

  .preview.seaglass-light {
    background:
      radial-gradient(circle at 20% 20%, #a9d0df, transparent 60%),
      radial-gradient(circle at 80% 90%, #bcd9dc, transparent 60%), #e6efed;
  }

  .seaglass-light :is(.side, .main, .bar) {
    background: rgb(255 255 255 / 0.6);
    border: 1px solid rgb(255 255 255 / 0.8);
  }

  .seaglass-light .h {
    background: #0c2024;
  }

  .seaglass-light .l {
    background: #2b5b69;
  }

  .preview.studio,
  .preview.studio-light {
    gap: 1px;
    padding: 0;
    border-radius: 0;
    background: #26262b;
  }

  .preview.studio-light {
    background: #c6c6ce;
    border: 1px solid #c6c6ce;
  }

  .studio :is(.side, .main, .bar),
  .studio-light :is(.side, .main, .bar) {
    border-radius: 0;
    background: #0f0f11;
  }

  .studio-light :is(.side, .main, .bar) {
    background: #f5f5f7;
  }

  .studio-light .h {
    background: #7f4100;
  }

  .studio-light .l {
    background: #54545d;
  }

  .studio .h {
    background: #ffb547;
  }

  .studio .l {
    background: #85858f;
  }

  .preview.atelier,
  .preview.atelier-dark {
    gap: 0;
    padding: 0;
    background: #f3efe6;
    border: 1px solid #dcd3c1;
  }

  .preview.atelier-dark {
    background: #1a1815;
    border-color: #403a31;
  }

  .atelier .side,
  .atelier-dark .side {
    border-right: 1px solid #dcd3c1;
    border-radius: 0;
  }

  .atelier-dark .side {
    border-right-color: #403a31;
  }

  .atelier .bar,
  .atelier-dark .bar {
    border-top: 1px solid #1c1a16;
    border-radius: 0;
  }

  .atelier-dark .bar {
    border-top-color: #ece5d8;
  }

  .atelier .h,
  .atelier-dark .h {
    height: 12px;
    background: #1c1a16;
  }

  .atelier-dark .h {
    background: #ece5d8;
  }

  .atelier-dark .l {
    background: #cec6b6;
  }

  .atelier .l {
    background: #6d675b;
  }

  .preview.acidwave {
    gap: 3px;
    background:
      radial-gradient(circle at 15% 15%, rgb(200 255 0 / 0.55), transparent 50%),
      radial-gradient(circle at 85% 70%, rgb(255 43 214 / 0.55), transparent 50%), #050507;
  }

  .acidwave .side,
  .acidwave .main,
  .acidwave .bar {
    border-radius: 2px;
    background: rgb(8 8 12 / 0.75);
    border: 1px solid rgb(200 255 0 / 0.35);
  }

  .acidwave .h {
    background: linear-gradient(180deg, #fff, #4d5560 50%, #eef3f7);
    box-shadow: 0 0 6px rgb(200 255 0 / 0.6);
  }

  .acidwave .l {
    background: #c8ff00;
  }

  .preview.surreal {
    position: relative;
    gap: 5px;
    padding: 8px;
    border-radius: 12px;
    background:
      radial-gradient(circle at 72% 62%, #f6b38a 0 16%, transparent 17%),
      linear-gradient(180deg, #e8d9f0, #fbe7d8 70%);
  }

  .surreal .side,
  .surreal .main,
  .surreal .bar {
    border-radius: 10px;
    background: rgb(255 250 244 / 0.8);
    box-shadow: 0 6px 10px -6px rgb(61 42 77 / 0.5);
  }

  .surreal .h {
    background: #3d2a4d;
    border-radius: 6px;
  }

  .surreal .l {
    background: #b49cbf;
  }

  .preview.surreal-dark {
    gap: 5px;
    padding: 8px;
    border-radius: 12px;
    background:
      radial-gradient(circle at 72% 62%, #e2d5f0 0 16%, transparent 17%),
      linear-gradient(180deg, #17122c, #4a3462 70%);
  }

  .surreal-dark :is(.side, .main, .bar) {
    border-radius: 10px;
    background: rgb(38 30 60 / 0.86);
    box-shadow: 0 6px 10px -6px rgb(6 3 16 / 0.8);
  }

  .surreal-dark .h {
    background: #f1e9f7;
    border-radius: 6px;
  }

  .surreal-dark .l {
    background: #cdb0dc;
  }

  .preview.solarpunk {
    gap: 5px;
    padding: 8px;
    border-radius: 12px;
    background:
      radial-gradient(circle at 82% 18%, #f3cf6b 0 14%, transparent 15%),
      radial-gradient(ellipse at 0% 100%, #2e6b3d 0 26%, transparent 27%),
      radial-gradient(ellipse at 100% 100%, #3f8a4f 0 22%, transparent 23%),
      linear-gradient(180deg, #f8efcc, #e6eecf 75%);
  }

  .solarpunk .side,
  .solarpunk .main,
  .solarpunk .bar {
    border-radius: 9px;
    background: rgb(251 249 236 / 0.82);
    box-shadow: 0 6px 10px -6px rgb(24 64 36 / 0.45);
  }

  .solarpunk .main {
    border-radius: 18px 18px 9px 9px;
  }

  .solarpunk .h {
    background: #15301d;
    border-radius: 6px;
  }

  .solarpunk .l {
    background: #2c7a41;
  }

  .preview.solarpunk-dark {
    gap: 5px;
    padding: 8px;
    border-radius: 12px;
    background:
      radial-gradient(circle at 82% 18%, #f0d58a 0 14%, transparent 15%),
      radial-gradient(ellipse at 0% 100%, #2a5a37 0 26%, transparent 27%),
      radial-gradient(ellipse at 100% 100%, #356a42 0 22%, transparent 23%),
      linear-gradient(180deg, #0c1a22, #1f4037 75%);
  }

  .solarpunk-dark :is(.side, .main, .bar) {
    border-radius: 9px;
    background: rgb(22 41 29 / 0.9);
    box-shadow: 0 6px 10px -6px rgb(0 0 0 / 0.7);
  }

  .solarpunk-dark .main {
    border-radius: 18px 18px 9px 9px;
  }

  .solarpunk-dark .h {
    background: #edf3dc;
    border-radius: 6px;
  }

  .solarpunk-dark .l {
    background: #a3d97f;
  }

  .preview.cyberpunk {
    gap: 3px;
    border-radius: 0;
    background:
      linear-gradient(180deg, transparent 62%, rgb(255 42 109 / 0.35)),
      repeating-linear-gradient(0deg, rgb(0 0 0 / 0.35) 0 1px, transparent 1px 3px), #06070d;
  }

  .cyberpunk .side,
  .cyberpunk .main,
  .cyberpunk .bar {
    border-radius: 0;
    background: rgb(9 11 20 / 0.85);
    border: 1px solid rgb(0 229 255 / 0.45);
  }

  .cyberpunk .main {
    clip-path: polygon(0 0, calc(100% - 8px) 0, 100% 8px, 100% 100%, 8px 100%, 0 calc(100% - 8px));
  }

  .cyberpunk .h {
    background: #fcee0a;
    box-shadow: 2px 0 0 rgb(255 42 109 / 0.7);
  }

  .cyberpunk .l {
    background: #00e5ff;
  }

  .preview.neumorph,
  .preview.neumorph-dark {
    gap: 7px;
    padding: 9px;
    border-radius: 12px;
    background: #e3e7ed;
  }

  .preview.neumorph-dark {
    background: #24272e;
  }

  .neumorph :is(.side, .main, .bar) {
    border-radius: 8px;
    background: #e3e7ed;
    box-shadow:
      3px 3px 6px rgb(150 162 184 / 0.6),
      -3px -3px 6px rgb(255 255 255 / 0.9);
  }

  .neumorph-dark :is(.side, .main, .bar) {
    border-radius: 8px;
    background: #24272e;
    box-shadow:
      3px 3px 6px rgb(0 0 0 / 0.5),
      -3px -3px 6px rgb(255 255 255 / 0.06);
  }

  .neumorph .h {
    background: #252b36;
  }

  .neumorph .l {
    background: #3f56c9;
  }

  .neumorph-dark .h {
    background: #e4e8ef;
  }

  .neumorph-dark .l {
    background: #8fa2ff;
  }

  .preview.terminal {
    gap: 3px;
    border-radius: 0;
    background:
      repeating-linear-gradient(0deg, rgb(0 0 0 / 0.3) 0 1px, transparent 1px 3px),
      radial-gradient(ellipse at center, #0a130a, #020402 80%);
  }

  .terminal :is(.side, .main, .bar) {
    border-radius: 0;
    background: transparent;
    border: 1px solid rgb(65 255 122 / 0.45);
  }

  .terminal .h {
    width: 55%;
    background: #41ff7a;
    box-shadow: 0 0 6px rgb(65 255 122 / 0.7);
  }

  /* The printout: banded listing paper. */
  .preview.terminal-light {
    gap: 3px;
    border-radius: 0;
    background: repeating-linear-gradient(180deg, #d3e5d5 0 9px, #f9fbf6 9px 18px);
  }

  .terminal-light :is(.side, .main, .bar) {
    border-radius: 0;
    background: rgb(249 251 246 / 0.55);
    border: 1px solid rgb(11 102 48 / 0.5);
  }

  .terminal-light .h {
    width: 55%;
    background: #0b6630;
  }

  .terminal-light .l {
    background: repeating-linear-gradient(90deg, rgb(11 102 48 / 0.75) 0 4px, transparent 4px 6px);
  }

  .preview.riso {
    gap: 5px;
    padding: 8px;
    border-radius: 4px;
    background:
      radial-gradient(circle at 12% 18%, rgb(200 22 111 / 0.55) 0 22%, transparent 23%),
      radial-gradient(circle at 88% 88%, rgb(11 95 165 / 0.5) 0 20%, transparent 21%), #f4efe4;
  }

  .riso :is(.side, .main, .bar) {
    border-radius: 3px;
    background: #faf7f0;
    border: 1.5px solid #1d1a2b;
    box-shadow: 3px 3px 0 rgb(11 95 165 / 0.45);
  }

  .riso .h {
    background: #1d1a2b;
    box-shadow: 2px 1px 0 rgb(200 22 111 / 0.6);
  }

  .riso .l {
    background: linear-gradient(transparent 40%, rgb(200 22 111 / 0.5) 40%);
  }

  .preview.riso-dark {
    gap: 5px;
    padding: 8px;
    border-radius: 4px;
    background:
      radial-gradient(circle at 12% 18%, rgb(255 108 176 / 0.6) 0 22%, transparent 23%),
      radial-gradient(circle at 88% 88%, rgb(77 159 232 / 0.55) 0 20%, transparent 21%), #17141f;
  }

  .riso-dark :is(.side, .main, .bar) {
    border-radius: 3px;
    background: #211d2c;
    border: 1.5px solid #cfc8bb;
    box-shadow: 3px 3px 0 rgb(77 159 232 / 0.5);
  }

  .riso-dark .h {
    background: #f4efe4;
    box-shadow: 2px 1px 0 rgb(255 108 176 / 0.7);
  }

  .riso-dark .l {
    background: linear-gradient(transparent 40%, rgb(255 108 176 / 0.7) 40%);
  }

  .preview.bauhaus,
  .preview.bauhaus-dark {
    gap: 4px;
    padding: 7px;
    border-radius: 0;
    background:
      radial-gradient(circle at 92% 8%, #c8231a 0 24%, transparent 25%),
      radial-gradient(circle at 0% 100%, #f2b80d 0 26%, transparent 27%), #f1ece0;
  }

  .preview.bauhaus-dark {
    background:
      radial-gradient(circle at 92% 8%, #ff5745 0 24%, transparent 25%),
      radial-gradient(circle at 0% 100%, #f2b80d 0 26%, transparent 27%), #161616;
  }

  .bauhaus :is(.side, .main, .bar),
  .bauhaus-dark :is(.side, .main, .bar) {
    border-radius: 0;
    background: #f7f3ea;
    border: 1.5px solid #141414;
  }

  .bauhaus-dark :is(.side, .main, .bar) {
    background: #1f1f1e;
    border-color: #d8d1c1;
  }

  .bauhaus .h {
    background: #141414;
  }

  .bauhaus .l {
    background: #1d4fa0;
  }

  .bauhaus-dark .h {
    background: #f1ece0;
  }

  .bauhaus-dark .l {
    background: #4a86e8;
  }

  .preview.aero {
    gap: 4px;
    border-radius: 0;
    background:
      linear-gradient(90deg, transparent 88%, #f2ee1d 88%),
      radial-gradient(circle, rgb(31 47 53 / 0.25) 0.8px, transparent 1.2px) 0 0 / 6px 6px,
      #d3eaee;
  }

  .aero :is(.side, .main, .bar) {
    border-radius: 0;
    background: #e3f2f4;
  }

  .aero .h {
    background: #1f2f35;
    box-shadow:
      0 4px 0 -1px #e3f2f4,
      0 6px 0 -1px #1f2f35;
  }

  .aero .l {
    background: #465b62;
  }

  .aero .bar {
    box-shadow:
      inset 4px 0 0 #f2ee1d,
      inset 6px 0 0 #1f2f35;
  }

  .preview.aero-dark {
    gap: 4px;
    border-radius: 0;
    background:
      linear-gradient(90deg, transparent 88%, #f2ee1d 88%),
      radial-gradient(circle, rgb(207 229 234 / 0.25) 0.8px, transparent 1.2px) 0 0 / 6px 6px,
      #15232a;
  }

  .aero-dark :is(.side, .main, .bar) {
    border-radius: 0;
    background: #1d2f38;
  }

  .aero-dark .h {
    background: #cfe5ea;
    box-shadow:
      0 4px 0 -1px #1d2f38,
      0 6px 0 -1px #cfe5ea;
  }

  .aero-dark .l {
    background: #b0c7ce;
  }

  .aero-dark .bar {
    box-shadow:
      inset 4px 0 0 #f2ee1d,
      inset 6px 0 0 #cfe5ea;
  }

  .terminal .l {
    background: repeating-linear-gradient(90deg, rgb(65 255 122 / 0.6) 0 4px, transparent 4px 6px);
  }

  .preview.alloy,
  .preview.alloy-dark {
    gap: 4px;
    border-radius: 0;
    background: linear-gradient(172deg, #eef1f3, #c6ccd2 45%, #dde1e5 55%, #b3bac2);
  }

  .preview.alloy-dark {
    background: linear-gradient(172deg, #3c4148, #22262b 45%, #30353b 55%, #191c20);
  }

  /* A list, not `:is()`: as specific as the rules of the dark variant below, which follow it. */
  .alloy :is(.side, .main),
  .alloy-dark :is(.side, .main) {
    border-radius: 0;
    background: rgb(234 237 240 / 0.6);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.7);
    clip-path: polygon(0 0, calc(100% - 6px) 0, 100% 6px, 100% 100%, 0 100%);
  }

  .alloy-dark :is(.side, .main) {
    background: rgb(38 42 48 / 0.85);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.07);
  }

  :is(.alloy, .alloy-dark) .bar {
    border-radius: 0;
    background:
      linear-gradient(90deg, #c3261f 0 10px, transparent 10px),
      repeating-linear-gradient(-55deg, rgb(255 255 255 / 0.18) 0 1px, transparent 1px 4px) right
        4px center / 18px 70% no-repeat,
      #121417;
    clip-path: polygon(6px 0, 100% 0, 100% 100%, 0 100%, 0 6px);
  }

  .alloy .h {
    background: #15181c;
  }

  .alloy .l {
    background: #4a5159;
  }

  .alloy-dark .h {
    background: #e6e9ec;
  }

  .alloy-dark .l {
    background: #ffb21e;
  }

  .preview.midnight {
    background: #000;
  }

  .midnight :is(.side, .main, .bar) {
    background: #000;
    border: 1px solid rgb(255 255 255 / 0.16);
  }

  .midnight .h {
    background: #d4d4d4;
  }

  .midnight .l {
    background: #8c8c8c;
  }

  .preview.estampe {
    border-radius: 0;
    background:
      radial-gradient(circle at 86% 22%, #c13b24 0 9%, transparent 10%),
      repeating-radial-gradient(circle at 0 100%, #2f5f84 0 2px, transparent 2px 6px) left bottom /
        40% 45% no-repeat,
      linear-gradient(#e4dcc9, #f2eadb 30%);
  }

  .estampe :is(.side, .main, .bar) {
    border-radius: 0;
    background: rgb(248 243 231 / 0.9);
    border: 1px solid rgb(31 53 80 / 0.55);
    box-shadow:
      inset 0 0 0 2px #f8f3e7,
      inset 0 0 0 3px rgb(31 53 80 / 0.2);
  }

  .estampe .h {
    background: #1b2a3d;
  }

  .estampe .l {
    background: #2f5f84;
  }

  /* Night: a moon over indigo. */
  .preview.estampe-dark {
    border-radius: 0;
    background:
      radial-gradient(circle at 86% 22%, #ecdcb8 0 9%, transparent 10%),
      repeating-radial-gradient(circle at 0 100%, #6c9dc3 0 2px, transparent 2px 6px) left bottom /
        40% 45% no-repeat,
      linear-gradient(#0a111c, #141c29 30%);
  }

  .estampe-dark :is(.side, .main, .bar) {
    border-radius: 0;
    background: rgb(28 39 56 / 0.92);
    border: 1px solid rgb(185 200 216 / 0.55);
    box-shadow:
      inset 0 0 0 2px #1c2738,
      inset 0 0 0 3px rgb(185 200 216 / 0.2);
  }

  .estampe-dark .h {
    background: #ece3cf;
  }

  .estampe-dark .l {
    background: #6c9dc3;
  }

  .preview.artdeco {
    border-radius: 0;
    background:
      repeating-conic-gradient(
          from -60deg at 50% 120%,
          rgb(201 162 74 / 0.18) 0 2deg,
          transparent 2deg 8deg
        )
        0 0 / 100% 100%,
      #0a111e;
  }

  .artdeco :is(.side, .main, .bar) {
    border-radius: 0;
    background: rgb(12 20 35 / 0.92);
    border: 1px solid rgb(201 162 74 / 0.5);
    box-shadow:
      inset 0 0 0 2px #0c1423,
      inset 0 0 0 3px rgb(201 162 74 / 0.2);
  }

  .artdeco .h {
    background: #ece4d0;
  }

  .artdeco .l {
    background: #c9a24a;
  }

  .preview.artdeco-light {
    border-radius: 0;
    background:
      repeating-conic-gradient(
          from -60deg at 50% 120%,
          rgb(150 112 34 / 0.24) 0 2deg,
          transparent 2deg 8deg
        )
        0 0 / 100% 100%,
      #efe6d0;
  }

  .artdeco-light :is(.side, .main, .bar) {
    border-radius: 0;
    background: #faf4e4;
    border: 1px solid #b08a35;
    box-shadow:
      inset 0 0 0 2px #faf4e4,
      inset 0 0 0 3px rgb(150 112 34 / 0.3);
  }

  .artdeco-light .h {
    background: #14213a;
  }

  .artdeco-light .l {
    background: #b08a35;
  }

  .preview.cassette {
    border-radius: 3px;
    background:
      linear-gradient(
        transparent 70%,
        #d8692a 70% 76%,
        #d9a336 76% 82%,
        #7d7f35 82% 88%,
        transparent 88%
      ),
      #24180f;
  }

  .cassette :is(.side, .main, .bar) {
    border-radius: 3px;
    background: linear-gradient(#d8692a 0 2px, #d9a336 2px 4px, #7d7f35 4px 6px, #34251a 6px);
    border: 1px solid rgb(0 0 0 / 0.6);
  }

  .cassette .h {
    background: #f1e3c4;
  }

  .cassette .l {
    background: #ef8a3c;
  }

  .preview.cassette-light {
    border-radius: 3px;
    background:
      linear-gradient(
        transparent 70%,
        #d8692a 70% 76%,
        #d9a336 76% 82%,
        #7d7f35 82% 88%,
        transparent 88%
      ),
      #dfc59d;
  }

  .cassette-light :is(.side, .main, .bar) {
    border-radius: 3px;
    background: linear-gradient(#d8692a 0 2px, #d9a336 2px 4px, #7d7f35 4px 6px, #f6edd8 6px);
    border: 1px solid rgb(84 54 26 / 0.5);
  }

  .cassette-light .h {
    background: #2f1d0e;
  }

  .cassette-light .l {
    background: #7a2d07;
  }

  /* Velvet curtains on the edges, dark room. */
  .preview.seance {
    border-radius: 6px;
    background: linear-gradient(90deg, #7c141c 0 7%, transparent 7% 93%, #7c141c 93%), #0e0a0b;
  }

  .seance :is(.side, .main, .bar) {
    border-radius: 4px;
    background: #1a1214;
    border: 1px solid rgb(239 230 210 / 0.1);
  }

  .seance .h {
    background: #efe6d2;
  }

  .seance .l {
    background: #e65a5e;
  }

  /* Console: color blocks at the bottom, panels outlined in amber. */
  .preview.onboard {
    border-radius: 0;
    background:
      linear-gradient(
          90deg,
          #e0412c 0 8%,
          #f0862a 8% 16%,
          #f2c230 16% 24%,
          #3fa79a 24% 32%,
          transparent 32%
        )
        left 92% / 100% 6% no-repeat,
      #0b0c0b;
  }

  .onboard :is(.side, .main, .bar) {
    border-radius: 0;
    background: #151612;
    border: 1px solid rgb(243 214 162 / 0.3);
  }

  .onboard .h {
    background: #f3d6a2;
  }

  .onboard .l {
    background: #ffae3b;
  }

  .preview.onboard-light {
    border-radius: 0;
    background:
      linear-gradient(
          90deg,
          #e0412c 0 8%,
          #f0862a 8% 16%,
          #f2c230 16% 24%,
          #2f8a7e 24% 32%,
          transparent 32%
        )
        left 92% / 100% 6% no-repeat,
      #e3dfd1;
  }

  .onboard-light :is(.side, .main, .bar) {
    border-radius: 0;
    background: #f0ede1;
    border: 1px solid rgb(75 66 49 / 0.35);
  }

  .onboard-light .h {
    background: #2a261d;
  }

  .onboard-light .l {
    background: #883900;
  }

  /* Blind shadows slanting across the black. */
  .preview.noir {
    border-radius: 0;
    background:
      repeating-linear-gradient(160deg, rgb(255 255 255 / 0.1) 0 4px, transparent 4px 9px) right
        top / 60% 70% no-repeat,
      #0c0c0c;
  }

  .noir :is(.side, .main, .bar) {
    border-radius: 0;
    background: #171717;
    border: 1px solid rgb(255 255 255 / 0.1);
  }

  .noir .h {
    background: #d9d9d9;
  }

  .noir .l {
    background: #f2f2f2;
  }

  /* Pink striped wallpaper, burgundy wainscoting. */
  .preview.hotel {
    border-radius: 2px;
    background:
      linear-gradient(transparent 86%, #d6a23c 86% 88%, #6a1d31 88%),
      repeating-linear-gradient(90deg, #f4e1e1 0 6px, #e7b9bf 6px 10px);
  }

  .hotel :is(.side, .main, .bar) {
    border-radius: 2px;
    background: #fbf1ef;
    border: 1px solid #4e1424;
  }

  .hotel .h {
    background: #4e1424;
  }

  .hotel .l {
    background: #8e2240;
  }

  .preview.hotel-dark {
    border-radius: 2px;
    background:
      linear-gradient(transparent 86%, #d6a23c 86% 88%, #190810 88%),
      repeating-linear-gradient(90deg, #2b1018 0 6px, #471a27 6px 10px);
  }

  .hotel-dark :is(.side, .main, .bar) {
    border-radius: 2px;
    background: #39161f;
    border: 1px solid #f3d9d8;
  }

  .hotel-dark .h {
    background: #f3d9d8;
  }

  .hotel-dark .l {
    background: #f5a3b6;
  }

  /* Pale sky, low horizon, dunes. */
  .preview.desert {
    border-radius: 2px;
    background:
      radial-gradient(ellipse 80% 30% at 30% 100%, #c98d4a 60%, transparent 61%),
      linear-gradient(#ece3d3, #e9d8b8 70%, #d9bf93 70%);
  }

  .desert :is(.side, .main, .bar) {
    border-radius: 2px;
    background: rgb(243 232 210 / 0.9);
  }

  .desert .h {
    background: #3a2416;
  }

  .desert .l {
    background: #1f3a6b;
  }

  .preview.desert-dark {
    border-radius: 2px;
    background:
      radial-gradient(circle at 78% 18%, #efe3cb 0 7%, transparent 8%),
      radial-gradient(ellipse 80% 30% at 30% 100%, #6e5147 60%, transparent 61%),
      linear-gradient(#0d1424, #2b2a3f 70%, #3d3546 70%);
  }

  .desert-dark :is(.side, .main, .bar) {
    border-radius: 2px;
    background: rgb(30 32 49 / 0.92);
  }

  .desert-dark .h {
    background: #f2e4ca;
  }

  .desert-dark .l {
    background: #a4c3f5;
  }

  /* Orange and red cut-outs slanted on black paper. */
  .preview.generique {
    border-radius: 0;
    background:
      linear-gradient(-8deg, transparent 78%, #c8321a 78% 86%, transparent 86%),
      linear-gradient(20deg, transparent 62%, #e8761c 62%), #161412;
  }

  .generique :is(.side, .main, .bar) {
    border-radius: 0;
    background: #221e1a;
  }

  .generique .h {
    background: #efe4cc;
  }

  .generique .l {
    background: #ef7d24;
  }

  /* The cover, the only touch of color. */
  .midnight .bar {
    background: linear-gradient(90deg, #4f95b0 0 14%, #000 14%);
  }

  /* After the theme rules, whose margins are too wide for this size. Studio and Atelier, edge to edge,
     keep theirs. */
  .preview.tiny {
    height: 38px;
  }

  .preview.tiny:not(.studio, .studio-light, .atelier, .atelier-dark) {
    gap: 2px;
    padding: 3px;
  }

  .tiny .main {
    gap: 2px;
    padding: 3px;
  }

  .tiny .h {
    height: 4px;
  }

  .tiny .l {
    height: 2px;
  }
</style>
