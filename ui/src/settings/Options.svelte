<script lang="ts" generics="T extends string">
  // Choices that need a word of explanation each.
  import type { Snippet } from "svelte";

  let {
    value,
    options,
    label,
    picture,
    onchange,
  }: {
    value: T;
    options: { value: T; title: string; text?: string }[];
    label: string;
    picture?: Snippet<[T]>;
    onchange: (value: T) => void;
  } = $props();

  function onkeydown(event: KeyboardEvent) {
    const way = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!way) return;
    event.preventDefault();
    const next = (options.findIndex((option) => option.value === value) + way + options.length) % options.length;
    onchange(options[next].value);
    (event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("button")[next].focus();
  }
</script>

<div role="radiogroup" aria-label={label} tabindex="-1" {onkeydown}>
  {#each options as option (option.value)}
    <button role="radio" aria-checked={option.value === value} tabindex={option.value === value ? 0 : -1} onclick={() => onchange(option.value)}>
      {@render picture?.(option.value)}
      <strong>{option.title}</strong>
      {#if option.text}<small class="dim">{option.text}</small>{/if}
    </button>
  {/each}
</div>

<style>
  div {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(118px, 1fr));
    gap: 8px;
  }
  button {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 11px 13px;
    border-radius: var(--r1);
    background: var(--raised);
    transition: background var(--quick);
  }
  button:hover {
    background: var(--hover);
  }
  [aria-checked="true"] {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 2px var(--accent-line);
  }
  strong {
    font-weight: 620;
  }
  small {
    font-size: 12.5px;
    line-height: 1.3;
  }
</style>
