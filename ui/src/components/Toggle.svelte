<script lang="ts">
  let { on, label, disabled = false, onchange }: { on: boolean; label: string; disabled?: boolean; onchange: (on: boolean) => void } = $props();
</script>

<button role="switch" aria-checked={on} aria-label={label} {disabled} onclick={() => onchange(!on)}><i></i></button>

<style>
  button {
    flex: none;
    width: 38px;
    height: 22px;
    padding: 3px;
    border-radius: 11px;
    background: var(--hover);
    box-shadow: inset 0 0 0 1px var(--edge);
    transition: background var(--quick);
  }
  i {
    display: block;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--dim);
    transition:
      transform var(--quick) var(--ease),
      background var(--quick);
  }
  [aria-checked="true"] {
    background: var(--accent-fill);
    /* In a light window a light colour alone would not show where it ends. */
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }
  [aria-checked="true"] i {
    background: var(--on-accent);
    transform: translateX(calc(16px * var(--side)));
  }
  button:disabled {
    opacity: 0.45;
  }
</style>
