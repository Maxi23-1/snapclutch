<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { dismiss, toasts } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  // Over dialogs too, which a z-index alone does not manage.
  const float = (node: HTMLElement) => {
    $effect(() => {
      if (!toasts.length) return node.hidePopover();
      node.hidePopover();
      node.showPopover();
    });
  };
</script>

<div class="toasts" role="status" popover="manual" {@attach float}>
  {#each toasts as toast (toast.id)}
    <div class={["toast", toast.tone]}>
      {#if toast.tone !== "plain"}<Icon name={toast.tone === "bad" ? "warning" : "check"} />{/if}
      <span>{toast.text}</span>
      {#if toast.action}
        {const action = $derived(toast.action)}
        <button class="act" onclick={() => (action.run(), dismiss(toast.id))}>{action.label}</button>
      {/if}
      <button class="close" aria-label={t("action.close")} onclick={() => dismiss(toast.id)}><Icon name="close" size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    inset: auto 0 18px;
    width: fit-content;
    max-width: calc(100vw - 32px);
    margin: 0 auto;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    overflow: visible;
  }
  .toasts:popover-open {
    display: grid;
    justify-items: center;
    gap: 8px;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 42px;
    padding-inline: 15px 7px;
    border-radius: var(--r2);
    background: var(--raised);
    font-weight: 530;
    box-shadow: var(--shadow), 0 0 0 1px var(--edge);
    animation: rise var(--slow) var(--ease);
  }
  .good > :global(svg) {
    color: var(--good);
  }
  .bad > :global(svg) {
    color: var(--bad);
  }
  .toast > span {
    padding: 8px 0;
  }
  button {
    height: 30px;
    border-radius: var(--r1);
  }
  .act {
    padding: 0 10px;
    color: var(--accent-text);
    font-weight: 650;
    white-space: nowrap;
  }
  .close {
    display: grid;
    place-items: center;
    width: 30px;
    opacity: 0.65;
  }
  button:hover {
    opacity: 1;
    background: rgb(128 128 128 / 0.25);
  }
</style>
