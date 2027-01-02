<script lang="ts">
  // Backdrop specific to each theme, behind the shell or behind the "Now playing" view.
  import { nowPlayingBackground, ui } from "../../lib/stores/ui.svelte";
  import { familyOf } from "../../lib/themes";
  import Ambient from "../Ambient.svelte";
  import AcidField from "./AcidField.svelte";
  import SurrealScene from "./SurrealScene.svelte";
  import SolarScene from "./SolarScene.svelte";
  import CyberScene from "./CyberScene.svelte";
  import RisoPaper from "./RisoPaper.svelte";
  import BauhausComposition from "./BauhausComposition.svelte";
  import AeroLivery from "./AeroLivery.svelte";
  import AlloyBody from "./AlloyBody.svelte";
  import EstampeScene from "./EstampeScene.svelte";
  import DecoScene from "./DecoScene.svelte";
  import CassetteDeck from "./CassetteDeck.svelte";
  import SeanceHall from "./SeanceHall.svelte";
  import OnboardDeck from "./OnboardDeck.svelte";
  import NoirBlinds from "./NoirBlinds.svelte";
  import HotelWallpaper from "./HotelWallpaper.svelte";
  import DesertHorizon from "./DesertHorizon.svelte";
  import GeneriqueCutouts from "./GeneriqueCutouts.svelte";

  let { context = "shell" }: { context?: "shell" | "nowplaying" } = $props();

  /** Both variants of a family share their backdrop, which takes its colors from the tokens. */
  const family = $derived(familyOf(ui.settings.theme));
  const intense = $derived(context === "nowplaying");
  /** Chosen for "Now playing" (#530): elsewhere, the panels cover most of the artwork. */
  const background = $derived(intense ? nowPlayingBackground() : "theme");
</script>

<div class="backdrop">
  {#if background === "plain"}
    <!-- The background color of the view. -->
  {:else if background === "cover" || family === "seaglass" || (family === "studio" && intense)}
    <Ambient intensity={intense ? 1.4 : 1} />
  {:else if family === "acidwave"}
    <AcidField {intense} />
  {:else if family === "surreal"}
    <SurrealScene {intense} />
  {:else if family === "solarpunk"}
    <SolarScene {intense} />
  {:else if family === "cyberpunk"}
    <CyberScene {intense} />
  {:else if family === "riso"}
    <RisoPaper {intense} />
  {:else if family === "bauhaus"}
    <BauhausComposition {intense} />
  {:else if family === "aero"}
    <AeroLivery {intense} />
  {:else if family === "alloy"}
    <AlloyBody {intense} />
  {:else if family === "estampe"}
    <EstampeScene {intense} />
  {:else if family === "artdeco"}
    <DecoScene {intense} />
  {:else if family === "cassette"}
    <CassetteDeck {intense} />
  {:else if family === "seance"}
    <SeanceHall {intense} />
  {:else if family === "onboard"}
    <OnboardDeck {intense} />
  {:else if family === "noir"}
    <NoirBlinds {intense} />
  {:else if family === "hotel"}
    <HotelWallpaper {intense} />
  {:else if family === "desert"}
    <DesertHorizon {intense} />
  {:else if family === "generique"}
    <GeneriqueCutouts {intense} />
  {/if}
</div>

<style>
  /* Without a box: backdrops are placed as before relative to the shell. */
  .backdrop {
    display: contents;
  }

  /* Android (gitea#158): frozen backdrops. Their animations (blurred washes, grids, rain...)
     made the screen recompose on every frame during playback (140% CPU on the
     S21 in Acidwave); only the progress bar moves. Also applies to future backdrops. */
  :global(:root[data-platform="android"]) .backdrop :global(*),
  :global(:root[data-platform="android"]) .backdrop :global(*::before),
  :global(:root[data-platform="android"]) .backdrop :global(*::after) {
    animation: none !important;
  }
</style>
