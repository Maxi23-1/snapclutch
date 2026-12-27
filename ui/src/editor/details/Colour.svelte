<script lang="ts">
  // A colour field with the colours that people use for videos.
  import type { Snippet } from "svelte";
  let { label, value, onchange, end }: { label: string; value: string; onchange: (color: string, done: boolean) => void; end?: Snippet } = $props();
  const USUAL = ["#ffffff", "#101113", "#ffc533", "#ff3b30", "#3fd07a", "#3d9bff", "#e0457b"];
</script>

<div class="colour">
  <span class="grow cut">{label}</span>
  {#each USUAL as color (color)}<button class="dot" style:background={color} aria-label={color} aria-pressed={value === color} onclick={() => onchange(color, true)}></button>{/each}
  <input type="color" {value} aria-label={label} oninput={(event) => onchange(event.currentTarget.value, false)} onchange={(event) => onchange(event.currentTarget.value, true)} />
  {@render end?.()}
</div>

<style>
  .colour {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 36px;
    color: var(--dim);
    font-size: 14px;
  }
  .dot {
    width: 15px;
    height: 15px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px var(--edge);
  }
  .dot[aria-pressed="true"] {
    outline: 2px solid var(--text);
    outline-offset: 1.5px;
  }
  input {
    width: 30px;
    height: 24px;
    margin-inline-start: 5px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: none;
    overflow: hidden;
  }
  input::-webkit-color-swatch-wrapper {
    padding: 0;
  }
  input::-webkit-color-swatch {
    border: 1px solid var(--edge);
    border-radius: 6px;
  }
</style>
