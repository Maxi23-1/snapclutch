<script lang="ts">
  // A sound as marks of different height. Draws only what is in view, whatever the zoom.
  import { app } from "../lib/state.svelte";

  let {
    peaks,
    from = 0,
    to = 1,
    scale = 1,
    colour = "--dim",
  }: {
    /** Lowest and highest value of each piece, as they come from `wave/`. */
    peaks: Int16Array | null;
    /** The part in view, as shares of the whole. */
    from?: number;
    to?: number;
    /** The volume. */
    scale?: number;
    /** Name of a colour in app.css. */
    colour?: string;
  } = $props();

  const STEP = 4;
  const WIDE = 2;
  let canvas = $state<HTMLCanvasElement | null>(null);
  let width = $state(0);
  let height = $state(0);

  $effect(() => {
    // The colour is another one in another theme.
    void app.settings;
    if (!canvas || !width || !height) return;
    const ratio = devicePixelRatio;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    const pen = canvas.getContext("2d")!;
    pen.scale(ratio, ratio);
    pen.fillStyle = getComputedStyle(canvas).getPropertyValue(colour);
    const pieces = (peaks?.length ?? 0) / 2;
    const perPixel = ((to - from) * pieces) / width;
    // The marks belong to places in the sound, not to places on the screen, so they do not flicker.
    const start = (from * pieces) / perPixel;
    for (let x = -(start % STEP); x < width; x += STEP) {
      let high = 0;
      if (peaks) {
        const first = Math.max(0, Math.floor((start + x) * perPixel));
        const last = Math.min(pieces, Math.max(first + 1, Math.ceil((start + x + STEP) * perPixel)));
        for (let i = first; i < last; i++) high = Math.max(high, -peaks[i * 2], peaks[i * 2 + 1]);
      }
      const tall = Math.max(1, Math.min(1, (high / 32768) * scale) * (height - 2));
      pen.fillRect(x, (height - tall) / 2, WIDE, tall);
    }
  });
</script>

<div bind:clientWidth={width} bind:clientHeight={height}><canvas bind:this={canvas} aria-hidden="true"></canvas></div>

<style>
  div {
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
