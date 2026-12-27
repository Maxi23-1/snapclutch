<script lang="ts">
  // A number with its slider. The number itself can be typed, a double click on the slider puts it back.
  import type { Snippet } from "svelte";
  import Slider from "../../components/Slider.svelte";
  import { number } from "../../lib/i18n.svelte";

  let {
    label,
    value,
    min,
    max,
    step = 0.01,
    log = false,
    unit = "",
    times = 1,
    digits,
    reset,
    disabled = false,
    colour,
    oninput,
    end,
  }: {
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    /** Every step of the slider changes it by the same factor. */
    log?: boolean;
    unit?: string;
    /** What the number is multiplied with for reading, such as 100 for percent. */
    times?: number;
    digits?: number;
    reset?: number;
    disabled?: boolean;
    /** Name of a colour in app.css, for the volume of a sound. */
    colour?: string;
    /** `done` is false while the slider moves. */
    oninput: (value: number, done: boolean) => void;
    /** Stands behind the number. */
    end?: Snippet;
  } = $props();

  const places = $derived(digits ?? (step * times >= 1 ? 0 : step * times >= 0.1 ? 1 : 2));
  const shown = $derived(number(value * times, places));
  const near = $derived(["%", "°", "×"].includes(unit));
  const place = (value: number) => (log ? Math.log(Math.max(min, value) / min) / Math.log(max / min) : value);
  const back = (at: number) => (log ? min * (max / min) ** at : at);

  function typed(input: HTMLInputElement) {
    // As it is written where the user lives, with a comma or a point.
    const next = Number(input.value.replace(/[^\d,.\-−]/g, "").replace("−", "-").replace(",", ".")) / times;
    if (input.value.trim() && Number.isFinite(next)) oninput(Math.min(max, Math.max(min, next)), true);
    input.value = shown;
  }
</script>

<div class={["amount", { disabled }]}>
  <span class="name cut">{label}</span>
  <label class={["value num", { near }]}>
    <input inputmode="decimal" size={Math.max(2, shown.length)} value={shown} {disabled} aria-label={label} onfocus={(event) => event.currentTarget.select()} onchange={(event) => typed(event.currentTarget)} onkeydown={(event) => (event.key === "Enter" || event.key === "Escape") && event.currentTarget.blur()} />{#if unit}<span>{unit}</span>{/if}
  </label>
  {@render end?.()}
  <span class="slide"><Slider value={place(value)} min={log ? 0 : min} max={log ? 1 : max} step={log ? 0.001 : step} label={label} text="{shown} {unit}" reset={reset === undefined ? undefined : place(reset)} {disabled} {colour} oninput={(at) => oninput(back(at), false)} onchange={(at) => oninput(back(at), true)} /></span>
</div>

<style>
  .amount {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    min-height: 46px;
    font-size: 14px;
  }
  .disabled {
    opacity: 0.5;
  }
  .name {
    flex: 1;
    min-width: 0;
    color: var(--dim);
  }
  .value {
    display: flex;
    align-items: baseline;
    gap: 3px;
    padding: 1px 5px;
    margin-inline-end: -5px;
    border-radius: 5px;
    font-weight: 600;
  }
  .value.near {
    gap: 0;
  }
  .value:hover,
  .value:focus-within {
    background: var(--raised);
  }
  input {
    field-sizing: content;
    min-width: 1ch;
    padding: 0;
    border: 0;
    outline: none;
    background: none;
    text-align: end;
    user-select: text;
  }
  .value span {
    color: var(--dim);
    font-weight: 500;
  }
  .slide {
    flex-basis: 100%;
    margin-top: -3px;
  }
</style>
