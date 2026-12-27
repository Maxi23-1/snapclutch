<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  let { icon, title, text, children }: { icon: IconName; title: string; text?: string; children?: Snippet } = $props();
</script>

<div class="empty">
  <span><Icon name={icon} size={30} /></span>
  <h2>{title}</h2>
  {#if text}<p class="dim">{text}</p>{/if}
  {#if children}<div class="row">{@render children()}</div>{/if}
</div>

<style>
  .empty {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 6px;
    height: 100%;
    min-height: 260px;
    padding: 32px;
    text-align: center;
  }
  span {
    margin-bottom: 8px;
    color: var(--faint);
  }
  p {
    max-width: 46ch;
    text-wrap: pretty;
  }
  .row {
    margin-top: 14px;
    flex-wrap: wrap;
    justify-content: center;
  }
</style>
