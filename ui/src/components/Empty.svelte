<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  let { icon, title, text, colour, children }: { icon: IconName; title: string; text?: string; /** Name of a colour in app.css, otherwise the accent. */ colour?: string; children?: Snippet } = $props();
</script>

<div class="empty" style:--tint={colour && `var(${colour})`}>
  <span class="tile"><Icon name={icon} size={30} /></span>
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
    position: relative;
    width: 68px;
    height: 68px;
    margin-bottom: 14px;
    border-radius: var(--r3);
  }
  /* A soft light behind it. */
  span::before {
    content: "";
    position: absolute;
    inset: -90px;
    background: radial-gradient(closest-side, color-mix(in srgb, var(--tint, var(--accent)) 11%, transparent), transparent);
    pointer-events: none;
  }
  .empty > :not(span) {
    position: relative;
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
