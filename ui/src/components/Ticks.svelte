<script lang="ts">
  // How much of something there is, as marks on a ruler. The same marks measure time in the player.
  let {
    value,
    tone = "accent",
    height = 8,
    label,
    alive = false,
    colour,
    sweep = 0,
  }: {
    /** 0 to 1, or `null` while it is not known. */
    value: number | null;
    tone?: "accent" | "text" | "good" | "bad";
    height?: number;
    /** Without one it is hidden from screen readers, for places that say it in words. */
    label?: string;
    /** Moves on slowly between two reports. */
    alive?: boolean;
    /** Name of a colour in app.css, instead of a tone. */
    colour?: string;
    /** Every new number sends a light along the marks once. */
    sweep?: number;
  } = $props();
</script>

<div
  class={["ticks", tone, { alive, unknown: value === null }]}
  style:height="{height}px"
  role={label ? "progressbar" : undefined}
  aria-hidden={label ? undefined : true}
  aria-label={label}
  aria-valuenow={value === null ? undefined : Math.round(value * 100)}
>
  {#if sweep}{#key sweep}<b></b>{/key}{/if}
  <i style:background={colour && `var(${colour})`} style:transform={value === null ? undefined : `scaleX(${Math.min(1, Math.max(0, value))})`}></i>
</div>

<style>
  .ticks {
    position: relative;
    width: 100%;
    overflow: hidden;
    background: var(--ticks-ground, var(--edge));
    mask: repeating-linear-gradient(to right, #000 0 2px, transparent 2px 5px);
    -webkit-mask: repeating-linear-gradient(to right, #000 0 2px, transparent 2px 5px);
  }
  i {
    position: absolute;
    inset: 0;
    background: var(--accent-fill);
    transform-origin: left;
  }
  :global([dir="rtl"]) i {
    transform-origin: right;
  }
  b {
    position: absolute;
    inset-block: 0;
    left: 0;
    z-index: 1;
    width: 40%;
    background: linear-gradient(to right, transparent, rgb(255 255 255 / 0.85), transparent);
    transform: translateX(-100%);
    animation: sweep 0.9s ease-in-out;
  }
  @keyframes sweep {
    to {
      transform: translateX(260%);
    }
  }
  .alive i {
    transition: transform 0.4s linear;
  }
  .text i {
    background: var(--text);
  }
  .good i {
    background: var(--good);
  }
  .bad i {
    background: var(--bad);
  }
  .unknown i {
    width: 30%;
    animation: pass 1.1s linear infinite;
  }
  @keyframes pass {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
</style>
