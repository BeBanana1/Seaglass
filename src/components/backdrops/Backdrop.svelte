<script lang="ts">
  // Backdrop specific to each theme, behind the shell or behind the "Now playing" view.
  import { ui } from "../../lib/stores/ui.svelte";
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

  const theme = $derived(ui.settings.theme);
  const intense = $derived(context === "nowplaying");
</script>

<div class="backdrop">
  {#if theme === "seaglass" || (theme === "studio" && intense)}
    <Ambient intensity={intense ? 1.4 : 1} />
  {:else if theme === "acidwave"}
    <AcidField {intense} />
  {:else if theme === "surreal"}
    <SurrealScene {intense} />
  {:else if theme === "solarpunk"}
    <SolarScene {intense} />
  {:else if theme === "cyberpunk"}
    <CyberScene {intense} />
  {:else if theme === "riso"}
    <RisoPaper {intense} />
  {:else if theme === "bauhaus" || theme === "bauhaus-dark"}
    <BauhausComposition {intense} />
  {:else if theme === "aero"}
    <AeroLivery {intense} />
  {:else if theme === "alloy" || theme === "alloy-dark"}
    <AlloyBody {intense} />
  {:else if theme === "estampe"}
    <EstampeScene {intense} />
  {:else if theme === "artdeco"}
    <DecoScene {intense} />
  {:else if theme === "cassette"}
    <CassetteDeck {intense} />
  {:else if theme === "seance"}
    <SeanceHall {intense} />
  {:else if theme === "onboard"}
    <OnboardDeck {intense} />
  {:else if theme === "noir"}
    <NoirBlinds {intense} />
  {:else if theme === "hotel"}
    <HotelWallpaper {intense} />
  {:else if theme === "desert"}
    <DesertHorizon {intense} />
  {:else if theme === "generique"}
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
