<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let {
    title,
    width = 520,
    onclose,
    children,
    footer,
  }: {
    title: string;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
  } = $props();

  function show(node: HTMLDialogElement) {
    node.showModal();
    // Not the close button, which the browser would point at after a key press.
    if (document.activeElement?.classList.contains("close")) node.focus();
  }
</script>

<dialog
  tabindex="-1"
  {@attach show}
  style:width="min({width}px, calc(100vw - 32px))"
  aria-label={title}
  oncancel={(event) => (event.preventDefault(), onclose())}
  onmousedown={(event) => event.target === event.currentTarget && onclose()}
>
  <div class="box">
    <header>
      <h2 class="grow">{title}</h2>
      <button class="btn icon bare close" aria-label={t("action.close")} onclick={onclose}><Icon name="close" /></button>
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</dialog>

<style>
  dialog {
    max-width: none;
    max-height: calc(100vh - 32px);
    padding: 0;
    border: 0;
    outline: none;
    border-radius: var(--r3);
    background: var(--card);
    color: var(--text);
    box-shadow: var(--shadow), 0 0 0 1px var(--line);
    overflow: hidden;
    animation: grow var(--slow) var(--ease);
  }
  dialog::backdrop {
    background: var(--shade);
    animation: appear var(--quick);
  }
  .box {
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 32px);
  }
  header {
    display: flex;
    align-items: start;
    gap: 12px;
    padding: 18px 14px 10px 22px;
  }
  header h2 {
    padding-top: 5px;
  }
  .close {
    margin-inline-start: auto;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 2px 22px 22px;
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0 22px 20px;
  }
</style>
