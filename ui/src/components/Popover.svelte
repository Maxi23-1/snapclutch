<script lang="ts">
  // A small panel that belongs to a button. Closes with Escape and with a click elsewhere.
  import { onMount, type Snippet } from "svelte";
  import { placed } from "../lib/place";

  let {
    anchor,
    label,
    end = false,
    width = 320,
    onclose,
    children,
  }: {
    anchor: HTMLElement;
    label: string;
    /** Lines up with the end of the button instead of its start. */
    end?: boolean;
    width?: number;
    onclose: () => void;
    children: Snippet;
  } = $props();

  let panel = $state<HTMLElement | null>(null);

  // As a popover it is drawn over everything. Inside a dialog it stays part of it and can be clicked.
  const float = (node: HTMLElement) => {
    (anchor.closest("dialog") ?? document.body).append(node);
    node.showPopover();
    node.focus();
    return () => node.remove();
  };

  onMount(() => {
    const outside = (event: PointerEvent) => {
      const target = event.target as Element;
      // A menu that was opened from here is not outside.
      if (!panel?.contains(target) && !anchor.contains(target) && !target.closest(".menu-layer")) onclose();
    };
    addEventListener("pointerdown", outside, true);
    return () => removeEventListener("pointerdown", outside, true);
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    onclose();
    anchor.focus();
  }
</script>

<div
  bind:this={panel}
  popover="manual"
  role="dialog"
  aria-label={label}
  tabindex="-1"
  style:width="{width}px"
  {@attach float}
  {@attach placed(() => anchor.getBoundingClientRect(), { end })}
  {onkeydown}
>
  {@render children()}
</div>

<style>
  div {
    position: fixed;
    inset: auto;
    max-width: calc(100vw - 16px);
    max-height: calc(100vh - 16px);
    margin: 0;
    padding: 14px;
    overflow: auto;
    border: 0;
    outline: none;
    border-radius: var(--r2);
    background: var(--card);
    color: var(--text);
    box-shadow: var(--shadow), 0 0 0 1px var(--line);
    animation: rise var(--quick) var(--ease);
  }
</style>
