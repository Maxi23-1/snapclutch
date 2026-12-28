<script lang="ts">
  import { onMount } from "svelte";
  import DragGhost from "./components/DragGhost.svelte";
  import MenuHost from "./components/MenuHost.svelte";
  import TipHost from "./components/TipHost.svelte";
  import Toasts from "./components/Toasts.svelte";
  import { editPicture, importFiles, openClip } from "./lib/actions";
  import { call, listen, onFileDrop } from "./lib/bridge";
  import { isDraggingOut } from "./lib/drag.svelte";
  import { t, tn } from "./lib/i18n.svelte";
  import { commandKey, isTyping } from "./lib/keys";
  import { nav, type Page } from "./lib/nav.svelte";
  import { sheets } from "./lib/sheets.svelte";
  import { app, toast } from "./lib/state.svelte";
  import { mark } from "./lib/timing";
  import Icon from "./components/Icon.svelte";
  import Rail from "./shell/Rail.svelte";
  import Titlebar from "./shell/Titlebar.svelte";
  import Library from "./views/Library.svelte";

  // Everything but the library is loaded when it is opened.
  const PAGES = {
    editor: () => import("./views/Editor.svelte"),
    image: () => import("./views/Image.svelte"),
    games: () => import("./views/Games.svelte"),
    discover: () => import("./views/Discover.svelte"),
    settings: () => import("./views/Settings.svelte"),
  };
  /** Only the name, so that a new address on the same page does not build the page again. */
  const page = $derived(nav.now.page);
  const RAIL: Page[] = ["library", "editor", "image", "games", "discover", "settings"];

  let dropping = $state(false);

  onMount(() => {
    requestAnimationFrame(() => requestAnimationFrame(() => {
      mark("first picture");
      call("page_drawn").catch(() => {});
    }));
    listen("editImage", ({ id }) => editPicture(id));
    listen("clips", ({ added }) => {
      const recording = added.find((clip) => clip.kind === "recording" && clip.markers.length);
      // The library has a place for this offer.
      if (!recording || nav.now.page === "library") return;
      toast(tn("mark.offer", recording.markers.length), { action: { label: t("mark.look"), run: () => openClip(recording.id, recording.markers[0].at) } });
    });
    onFileDrop((event) => {
      // Our own clips, on their way to another program.
      if (isDraggingOut()) return;
      if (app.dropper) return app.dropper(event);
      dropping = event.type === "over";
      if (event.type === "drop") importFiles(event.paths);
    });
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || !app.settings.welcomed) return;
    const command = commandKey(event);
    if (command && event.code === "KeyK") app.finding = !app.finding;
    else if (command && /^Digit[1-6]$/.test(event.code)) nav.open(RAIL[Number(event.code.slice(5)) - 1]);
    else if (command && event.code === "Comma") nav.open("settings");
    else if (event.altKey && event.key === "ArrowLeft") nav.back();
    else if (event.altKey && event.key === "ArrowRight") nav.forward();
    else if (event.key === "?" && !isTyping(event)) sheets.open = { type: "keys" };
    else return;
    event.preventDefault();
  }

  function onmouseup(event: MouseEvent) {
    if (event.button === 3) nav.back();
    if (event.button === 4) nav.forward();
  }
</script>

<svelte:window
  {onkeydown}
  {onmouseup}
  oncontextmenu={(event) => !isTyping(event) && event.preventDefault()}
  ondragstart={(event) => event.preventDefault()}
/>

{#if !app.settings.welcomed}
  {#await import("./views/Welcome.svelte") then { default: Welcome }}<Welcome />{/await}
{:else}
  <div class="app">
    <Titlebar />
    <Rail />
    <main>
      {#if page === "library"}
        <Library />
      {:else}
        {#await PAGES[page]() then { default: Content }}<Content />{/await}
      {/if}
    </main>
  </div>
{/if}

{#if app.finding}{#await import("./shell/Palette.svelte") then { default: Palette }}<Palette />{/await}{/if}
{#if sheets.open}{#await import("./shell/Sheets.svelte") then { default: Sheets }}<Sheets />{/await}{/if}
{#if dropping}
  <div class="drop"><div><Icon name="import" size={34} /><h1>{t("library.dropHere")}</h1></div></div>
{/if}
<DragGhost />
<MenuHost />
<TipHost />
<Toasts />

<style>
  .app {
    display: grid;
    grid-template: 54px minmax(0, 1fr) / 60px minmax(0, 1fr);
    height: 100%;
  }
  .app > :global(header) {
    grid-column: 1 / -1;
  }
  main {
    position: relative;
    display: flex;
    min-width: 0;
    min-height: 0;
  }
  .drop {
    position: fixed;
    inset: 0;
    z-index: 60;
    padding: 16px;
    background: var(--shade);
    animation: appear var(--quick);
    pointer-events: none;
  }
  .drop div {
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 12px;
    height: 100%;
    border: 2px dashed var(--accent-line);
    border-radius: var(--r3);
    background: var(--card);
  }
  .drop div > :global(svg) {
    color: var(--accent-text);
  }
</style>
