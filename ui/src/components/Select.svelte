<script lang="ts" generics="T extends string | number | null">
  import { menu, openMenu } from "../lib/menu.svelte";
  import Icon from "./Icon.svelte";

  let {
    value,
    options,
    label,
    disabled = false,
    onchange,
  }: {
    value: T;
    options: { value: T; label: string; note?: string }[];
    label: string;
    disabled?: boolean;
    onchange: (value: T) => void;
  } = $props();

  let button = $state<HTMLElement | null>(null);
  const shown = $derived(options.find((option) => option.value === value)?.label ?? "");
  const items = () =>
    options.map((option) => ({ label: option.label, note: option.note, checked: option.value === value, run: () => onchange(option.value) }));

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") openMenu(event, items);
  }
</script>

<button
  bind:this={button}
  {disabled}
  aria-label="{label}: {shown}"
  aria-haspopup="menu"
  aria-expanded={menu.open?.opener === button && button !== null}
  onclick={(event) => openMenu(event, items)}
  {onkeydown}
>
  <span class="grow cut">{shown}</span>
  <Icon name="chevron" size={16} />
</button>

<style>
  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: var(--control);
    padding-inline: 11px 8px;
    border-radius: var(--r1);
    background: var(--raised);
    font-weight: 560;
    transition: background var(--quick);
  }
  button:hover,
  button[aria-expanded="true"] {
    background: var(--hover);
  }
  button:disabled {
    opacity: 0.45;
    pointer-events: none;
  }
  button :global(svg) {
    color: var(--dim);
  }
</style>
