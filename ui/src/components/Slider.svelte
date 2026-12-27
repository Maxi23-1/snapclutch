<script lang="ts">
  let {
    value,
    min = 0,
    max = 1,
    step = 0.01,
    label,
    text,
    reset,
    disabled = false,
    colour,
    oninput,
    onchange,
  }: {
    value: number;
    min?: number;
    max?: number;
    step?: number;
    label: string;
    /** The value in words, for screen readers. */
    text?: string;
    /** A double click returns here. */
    reset?: number;
    disabled?: boolean;
    /** Name of a colour in app.css, for the volume of one of the sounds. Otherwise the accent. */
    colour?: string;
    /** While it moves. */
    oninput: (value: number) => void;
    /** When it was let go. */
    onchange?: (value: number) => void;
  } = $props();

  const share = $derived((Math.min(max, Math.max(min, value)) - min) / (max - min));
  /** Where the filled part begins. In the middle if there is a less and a more. */
  const from = $derived(min < 0 && max > 0 ? -min / (max - min) : null);
  const mark = $derived(reset === undefined || reset <= min || reset >= max ? null : (reset - min) / (max - min));
</script>

<span class={["slider", { both: from !== null }]} style:--share={share} style:--low={from === null ? 0 : Math.min(from, share)} style:--high={from === null ? share : Math.max(from, share)} style:--mark={mark ?? 0} style:--fill="var({colour ?? "--accent-fill"})">
  {#if mark !== null}<i></i>{/if}
  <input
    type="range"
    aria-label={label}
    aria-valuetext={text}
    {min}
    {max}
    {step}
    {value}
    {disabled}
    oninput={(event) => oninput(event.currentTarget.valueAsNumber)}
    onchange={(event) => onchange?.(event.currentTarget.valueAsNumber)}
    ondblclick={() => {
      if (reset === undefined) return;
      oninput(reset);
      onchange?.(reset);
    }}
  />
</span>

<style>
  .slider {
    position: relative;
    display: block;
    width: 100%;
    height: 22px;
    --knob: 12px;
  }
  /* Where it normally stands. */
  i {
    position: absolute;
    inset-inline-start: calc(var(--knob) / 2 + (100% - var(--knob)) * var(--mark) - 1px);
    top: 3px;
    width: 2px;
    height: 16px;
    background: var(--edge);
  }
  input {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    margin: 0;
    background: none;
    border-radius: 6px;
    --at: calc(var(--knob) / 2 + (100% - var(--knob)) * var(--high));
    --begin: 0%;
    --towards: right;
  }
  .both input {
    --begin: calc(var(--knob) / 2 + (100% - var(--knob)) * var(--low));
  }
  :global([dir="rtl"]) input {
    --towards: left;
  }
  input:disabled {
    opacity: 0.45;
  }
  input::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to var(--towards), var(--hover) var(--begin), var(--fill) var(--begin) var(--at), var(--hover) var(--at));
  }
  input::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: var(--knob);
    height: 18px;
    margin-top: -7px;
    border: 3px solid var(--slider-ground, var(--card));
    border-radius: 5px;
    background: var(--text);
  }
</style>
