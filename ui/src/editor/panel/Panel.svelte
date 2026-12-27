<script lang="ts">
  // The frame that all panels share: a field to search in, and what was found under it.
  import type { Snippet } from "svelte";
  import Icon from "../../components/Icon.svelte";

  let { query = $bindable(), placeholder, top, children }: { query?: string; placeholder?: string; top?: Snippet; children: Snippet } = $props();
</script>

{#if placeholder !== undefined || top}
  <div class="top">
    {#if placeholder !== undefined}
      <label><Icon name="search" size={16} /><input class="field" bind:value={query} {placeholder} aria-label={placeholder} spellcheck="false" onkeydown={(event) => event.key === "Escape" && (query ? (query = "") : event.currentTarget.blur())} /></label>
    {/if}
    {@render top?.()}
  </div>
{/if}
<div class="list">{@render children()}</div>

<style>
  .top {
    flex: none;
    display: flex;
    gap: 8px;
    padding: 10px 12px 2px;
  }
  label {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  label :global(svg) {
    position: absolute;
    top: calc(50% - 8px);
    inset-inline-start: 10px;
    color: var(--faint);
    pointer-events: none;
  }
  label .field {
    padding-inline-start: 34px;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 8px 12px 16px;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .list :global(h3) {
    margin: 14px 0 7px;
    color: var(--dim);
    font-size: 12.5px;
  }
  .list :global(h3:first-child) {
    margin-top: 4px;
  }
  .list :global(.cards) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(108px, 1fr));
    gap: 10px 8px;
  }
  .list :global(.card) {
    position: relative;
    display: block;
    width: 100%;
    min-width: 0;
    border-radius: var(--r1);
    font-size: 12.5px;
    font-weight: 530;
    touch-action: none;
  }
  .list :global(.card > .cut) {
    display: block;
  }
  .list :global(.card .shot) {
    position: relative;
    display: grid;
    place-items: center;
    aspect-ratio: 16 / 9;
    margin-bottom: 4px;
    border-radius: var(--r1);
    background: var(--raised);
    color: var(--faint);
    overflow: hidden;
  }
  .list :global(.card img),
  .list :global(.card canvas) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .list :global(.card .shot::after) {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    transition: box-shadow var(--quick);
  }
  .list :global(.card:hover .shot::after) {
    box-shadow: inset 0 0 0 2px var(--edge);
  }
  .list :global(.card .time) {
    position: absolute;
    inset-inline-end: 5px;
    bottom: 5px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgb(8 9 10 / 0.78);
    color: #fff;
    font-size: 11.5px;
    font-weight: 640;
  }
</style>
