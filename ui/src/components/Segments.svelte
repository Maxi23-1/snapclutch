<script lang="ts" generics="T extends string | number | boolean">
  // A few choices next to each other, one of which is on.
  import { tip } from "../lib/tip.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    value,
    options,
    label,
    onchange,
  }: {
    value: T;
    /** With an icon the label is only its tooltip. */
    options: { value: T; label: string; icon?: IconName }[];
    label: string;
    onchange: (value: T) => void;
  } = $props();

  function onkeydown(event: KeyboardEvent) {
    const way = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!way) return;
    event.preventDefault();
    const turned = document.documentElement.dir === "rtl" && event.key.match(/Left|Right/) ? -way : way;
    const at = options.findIndex((option) => option.value === value);
    const next = (at + turned + options.length) % options.length;
    onchange(options[next].value);
    (event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("button")[next].focus();
  }
</script>

<div role="radiogroup" aria-label={label} tabindex="-1" {onkeydown}>
  {#each options as option (option.value)}
    <button
      role="radio"
      aria-checked={option.value === value}
      aria-label={option.icon ? option.label : undefined}
      tabindex={option.value === value ? 0 : -1}
      class={{ icon: option.icon }}
      {@attach option.icon ? tip(option.label) : undefined}
      onclick={() => onchange(option.value)}
    >
      {#if option.icon}<Icon name={option.icon} />{:else}{option.label}{/if}
    </button>
  {/each}
</div>

<style>
  div {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border-radius: calc(var(--r1) + 2px);
    background: var(--raised);
  }
  button {
    height: calc(var(--control) - 4px);
    padding: 0 12px;
    border-radius: var(--r1);
    color: var(--dim);
    font-weight: 580;
    white-space: nowrap;
    transition:
      background var(--quick),
      color var(--quick);
  }
  .icon {
    padding: 0 8px;
  }
  button:hover {
    color: var(--text);
  }
  [aria-checked="true"].icon {
    color: var(--accent-text);
  }
  [aria-checked="true"] {
    background: var(--accent-soft);
    color: var(--text);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-line) 55%, transparent);
  }
</style>
