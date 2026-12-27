<script lang="ts">
  // A name with something to choose next to it.
  import type { Snippet } from "svelte";
  let { label, children }: { label: string; children: Snippet } = $props();
</script>

<div><span class="cut">{label}</span>{@render children()}</div>

<style>
  div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 40px;
    font-size: 14px;
  }
  span {
    flex: 0 1 auto;
    color: var(--dim);
  }
</style>
