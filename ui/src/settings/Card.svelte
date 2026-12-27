<script lang="ts">
  import type { Snippet } from "svelte";
  let { title, children }: { title?: string; children: Snippet } = $props();
</script>

<section>
  {#if title}<h2>{title}</h2>{/if}
  <div>{@render children()}</div>
</section>

<style>
  section {
    display: grid;
    gap: 10px;
  }
  h2 {
    font-size: 16px;
  }
  div {
    border-radius: var(--r2);
    background: var(--card);
    /* The line that a search draws at the edge follows the corners. */
    overflow: hidden;
  }
</style>
