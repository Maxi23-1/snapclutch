<script lang="ts">
  import { address } from "../lib/bridge";
  import { app } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { id, size = 20 }: { id: string | null; size?: number } = $props();
  const game = $derived(id ? app.gameById.get(id) : undefined);
  /** Icons that turned out not to load. */
  let broken = $state<string | null>(null);
</script>

{#if game?.icon && broken !== game.id}
  <img src={address(`icon/${game.id}`)} alt="" width={size} height={size} style:border-radius="{Math.round(size * 0.2)}px" onerror={() => (broken = game.id)} />
{:else if game}
  <span class="letter" style:width="{size}px" style:height="{size}px" style:font-size="{size * 0.52}px" style:border-radius="{Math.round(size * 0.2)}px" aria-hidden="true">{[...game.name][0]}</span>
{:else}
  <Icon name="system" {size} />
{/if}

<style>
  img,
  .letter {
    display: block;
    flex: none;
  }
  .letter {
    display: grid;
    place-items: center;
    background: var(--hover);
    color: var(--dim);
    font-weight: 700;
    line-height: 1;
  }
</style>
