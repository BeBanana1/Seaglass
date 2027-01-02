<!-- Settings › Themes (#513): the gallery, and beside it (above it when there is no room) the theme in
     use with the choices it keeps for itself. What goes for every theme is in `Display`. -->
<script lang="ts">
  import CurrentTheme from "../../components/CurrentTheme.svelte";
  import ThemePicker from "../../components/ThemePicker.svelte";

  let page = $state<HTMLElement>();
  let width = $state(0);
  /** Height of the page's scroll area: the panel that stays on screen must fit in it. 0: not
   *  measured yet. */
  let room = $state(0);

  /** Measured rather than left to CSS: the order of the page is also that of the Tab key. */
  const side = $derived(width >= 700);

  $effect(() => {
    const main = page?.closest("main");
    if (!main) return;
    const measure = () => (room = main.clientHeight);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(main);
    return () => observer.disconnect();
  });
</script>

<div class="themes-page" class:side bind:this={page} bind:clientWidth={width}>
  {#if side}
    <div><ThemePicker /></div>
    <div class="panel-column" style:--room={room > 0 ? `${room}px` : undefined}>
      <CurrentTheme side low={room > 0 && room < 600} />
    </div>
  {:else}
    <CurrentTheme />
    <div><ThemePicker /></div>
  {/if}
</div>

<style>
  .themes-page {
    display: grid;
    gap: 20px;
    margin: 0 10px 28px;
  }

  .themes-page.side {
    grid-template-columns: minmax(0, 1fr) 312px;
    align-items: start;
    gap: 24px;
  }

  .panel-column {
    position: sticky;
    top: 16px;
    max-height: calc(var(--room, 100vh) - 32px);
    overflow-y: auto;
  }
</style>
