<script lang="ts">
  // A number to type, or to change with the arrow keys and the wheel.
  let {
    value,
    min,
    max,
    step = 1,
    unit = "",
    label,
    width = 104,
    disabled = false,
    onchange,
  }: {
    value: number;
    min: number;
    max: number;
    step?: number;
    unit?: string;
    label: string;
    width?: number;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  function take(input: HTMLInputElement) {
    const typed = input.valueAsNumber;
    const next = Number.isFinite(typed) ? Math.min(max, Math.max(min, typed)) : value;
    input.value = String(next);
    if (next !== value) onchange(next);
  }
</script>

<label style:width="{width}px" class={{ disabled }}>
  <input type="number" class="num" aria-label={unit ? `${label} (${unit})` : label} {min} {max} {step} {value} {disabled} onchange={(event) => take(event.currentTarget)} onkeydown={(event) => event.key === "Enter" && take(event.currentTarget)} />
  {#if unit}<span>{unit}</span>{/if}
</label>

<style>
  label {
    display: flex;
    align-items: center;
    flex: none;
    height: var(--control);
    padding-inline: 11px;
    border-radius: var(--r1);
    background: var(--raised);
  }
  label:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  .disabled {
    opacity: 0.45;
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    padding: 0;
    background: none;
    outline: none;
    font-weight: 560;
    appearance: textfield;
    user-select: text;
    -webkit-user-select: text;
  }
  input::-webkit-inner-spin-button {
    appearance: none;
    -webkit-appearance: none;
  }
  span {
    color: var(--dim);
    font-size: 13.5px;
  }
</style>
