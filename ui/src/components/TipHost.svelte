<script lang="ts">
  import { tips } from "../lib/tip.svelte";
  import Keys from "./Keys.svelte";

  const EDGE = 6;

  function put(node: HTMLElement) {
    const { box, side } = tips.shown!;
    node.showPopover();
    const [w, h] = [node.offsetWidth, node.offsetHeight];
    const rtl = document.documentElement.dir === "rtl";
    let x = box.left + box.width / 2 - w / 2;
    let y = box.bottom + 7;
    if (side === "end") {
      x = rtl ? box.left - w - 9 : box.right + 9;
      y = box.top + box.height / 2 - h / 2;
    } else if (y + h + EDGE > innerHeight) y = box.top - h - 7;
    node.style.left = `${Math.max(EDGE, Math.min(x, innerWidth - w - EDGE))}px`;
    node.style.top = `${y}px`;
  }
</script>

{#if tips.shown}
  {#key tips.shown}
    <div popover="manual" aria-hidden="true" {@attach put}>
      {tips.shown.text}{#if tips.shown.keys}<Keys keys={tips.shown.keys} small />{/if}
    </div>
  {/key}
{/if}

<style>
  div {
    position: fixed;
    inset: auto;
    margin: 0;
    max-width: 300px;
    padding: 5px 9px;
    border: 0;
    border-radius: var(--r1);
    background: var(--text);
    color: var(--stage);
    font-size: 12.5px;
    font-weight: 550;
    pointer-events: none;
    animation: appear 0.09s;
    --key: transparent;
    --edge: color-mix(in srgb, currentColor 30%, transparent);
  }
  div:popover-open {
    display: flex;
    align-items: center;
    gap: 8px;
  }
</style>
