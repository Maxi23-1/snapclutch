<script module lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  /** What was opened and closed stays that way while going from clip to clip. */
  const folded = new SvelteMap<string, boolean>();
</script>

<script lang="ts">
  // A titled part of the right side that can be folded.
  import type { Snippet } from "svelte";
  import Icon from "../../components/Icon.svelte";

  let { id, title, closed = false, end, children }: { id: string; title: string; /** At first. */ closed?: boolean; end?: Snippet; children: Snippet } = $props();
  const open = $derived(!(folded.get(id) ?? closed));
</script>

<section>
  <header>
    <button aria-expanded={open} onclick={() => folded.set(id, open)}><span class={["sign", { open }]}><Icon name="chevron" size={15} /></span><h3>{title}</h3></button>
    {@render end?.()}
  </header>
  {#if open}<div class="in">{@render children()}</div>{/if}
</section>

<style>
  section {
    padding: 4px 0;
    border-bottom: 1px solid var(--line);
  }
  section:last-child {
    border-bottom: 0;
  }
  header {
    display: flex;
    align-items: center;
    height: 38px;
  }
  header button {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 5px;
    height: 100%;
    margin-inline-start: -4px;
  }
  .sign {
    display: grid;
    color: var(--faint);
    rotate: calc(-90deg * var(--side));
    transition: rotate var(--quick);
  }
  .sign.open {
    rotate: 0deg;
  }
  .in {
    padding-bottom: 8px;
  }
</style>
