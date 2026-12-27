<script lang="ts">
  import { keyParts } from "../lib/keys";
  let { keys, small = false, down = false }: { keys: string; small?: boolean; /** Being pressed. */ down?: boolean } = $props();
</script>

<span class={["keys", { small, down }]}>
  {#each keyParts(keys) as part, at (at)}<kbd>{part}</kbd>{/each}
</span>

<style>
  .keys {
    display: inline-flex;
    gap: 3px;
    flex: none;
    direction: ltr;
  }
  kbd {
    display: grid;
    place-items: center;
    min-width: 26px;
    height: 24px;
    padding: 0 6px;
    border-radius: calc(var(--round) * 8px);
    background: var(--key, var(--raised));
    box-shadow: inset 0 0 0 1px var(--edge), inset 0 -2px 0 var(--edge);
    font: inherit;
    font-size: 12px;
    font-weight: 660;
    line-height: 1;
    white-space: nowrap;
    transition:
      transform 0.08s,
      color 0.08s,
      background 0.08s;
  }
  .small kbd {
    min-width: 20px;
    height: 19px;
    padding: 0 5px;
    font-size: 11px;
    box-shadow: inset 0 0 0 1px var(--edge);
  }
  .down kbd {
    background: var(--key-down, var(--accent));
    color: var(--key-ink, var(--on-accent));
    transform: translateY(1px);
  }
</style>
