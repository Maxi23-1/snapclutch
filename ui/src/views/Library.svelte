<script lang="ts">
  import { nav } from "../lib/nav.svelte";
  import { library } from "../lib/library.svelte";
  import { app } from "../lib/state.svelte";
  import ClipGrid from "../library/ClipGrid.svelte";
  import Offer from "../library/Offer.svelte";
  import Side from "../library/Side.svelte";
  import Toolbar from "../library/Toolbar.svelte";
  import Tour from "../components/Tour.svelte";

  let width = $state(innerWidth);
  /** Too narrow for both, so the list lies over the clips and goes away after a choice. */
  const over = $derived(width < 900);
  let peek = $state(false);
  const open = $derived(over ? peek : library.side);
  const clip = $derived(nav.now.clip ? app.clipById.get(nav.now.clip) : undefined);

  function toggle() {
    if (over) peek = !peek;
    else library.side = !library.side;
  }

  $effect(() => {
    void nav.now;
    peek = false;
  });
</script>

<svelte:window onresize={() => (width = innerWidth)} />

{#if open}
  {#if over}<button class="veil" tabindex="-1" aria-hidden="true" onclick={toggle}></button>{/if}
  <aside class={{ over }}><Side /></aside>
{/if}
<section class={{ full: !open || over }} inert={clip !== undefined}>
  <Toolbar side={open} ontoggle={toggle} />
  {#if library.shelf === "all" && !library.filtered}<Offer />{/if}
  {#key library.shelf}<ClipGrid />{/key}
</section>

{#if clip}
  {#await import("../clip/ClipView.svelte") then { default: ClipView }}<ClipView {clip} />{/await}
{/if}

{#if app.clips.length && !clip}
  <Tour
    name="library"
    steps={[
      { at: "status", text: "tour.library.status" },
      { at: "keys", text: "tour.library.keys" },
      { at: "clip", text: "tour.library.clip" },
      { at: "copy", text: "tour.library.copy" },
      { at: "find", text: "tour.library.find" },
    ]}
  />
{/if}

<style>
  aside {
    flex: none;
    width: 236px;
    min-height: 0;
  }
  .over {
    position: absolute;
    inset-block: 0;
    inset-inline-start: 0;
    z-index: 20;
    background: var(--chrome);
    border-inline-end: 1px solid var(--line);
    animation: in var(--quick) var(--ease);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateX(calc(-16px * var(--side)));
    }
  }
  .veil {
    position: absolute;
    inset: 0;
    z-index: 19;
    background: var(--shade);
    animation: appear var(--quick);
  }
  section {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--stage);
    border-start-start-radius: var(--r3);
    overflow: hidden;
  }
</style>
