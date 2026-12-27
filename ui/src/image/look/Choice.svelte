<script lang="ts" generics="T extends string">
  // A few kinds of the same thing, each shown as a small drawing by the code that draws the real ones.
  import type { Snippet } from "svelte";
  import { tip } from "../../lib/tip.svelte";

  let { label, value, options, wide = false, picture, onchange }: { label: string; value: T; options: { value: T; label: string }[]; wide?: boolean; picture: Snippet<[T]>; onchange: (value: T) => void } = $props();
</script>

<div class={["kinds", { wide }]} role="radiogroup" aria-label={label}>
  {#each options as option (option.value)}
    <button role="radio" aria-checked={option.value === value} aria-label={option.label} {@attach tip(option.label)} onclick={() => onchange(option.value)}>{@render picture(option.value)}</button>
  {/each}
</div>

<style>
  .kinds {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(44px, 1fr));
    gap: 6px;
    padding: 4px 0 10px;
  }
  .wide {
    grid-template-columns: repeat(auto-fill, minmax(58px, 1fr));
  }
  button {
    display: grid;
    place-items: center;
    height: 42px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--text);
    overflow: hidden;
    transition: background var(--quick);
  }
  button:hover {
    background: var(--raised);
  }
  [aria-checked="true"] {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1.5px var(--accent-line);
  }
  button :global(canvas) {
    width: 100%;
    height: 100%;
  }
</style>
