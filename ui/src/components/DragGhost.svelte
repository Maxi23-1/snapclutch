<script lang="ts">
  import { address } from "../lib/bridge";
  import { drag } from "../lib/drag.svelte";
</script>

{#if drag.ids.length}
  <div style:transform="translate({drag.x + 12}px, {drag.y + 10}px)">
    <img src={address(`clip-thumb/${drag.ids[0]}`)} alt="" />
    {#if drag.ids.length > 1}<b class="num">{drag.ids.length}</b>{/if}
  </div>
{/if}

<style>
  div {
    position: fixed;
    top: 0;
    left: 0;
    z-index: 70;
    pointer-events: none;
  }
  img {
    display: block;
    width: 128px;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: var(--r1);
    box-shadow: var(--shadow), 0 0 0 2px var(--accent-line);
    opacity: 0.92;
  }
  b {
    position: absolute;
    inset-inline-end: -8px;
    top: -8px;
    min-width: 24px;
    padding: 2px 7px;
    border-radius: 12px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12.5px;
    text-align: center;
  }
</style>
