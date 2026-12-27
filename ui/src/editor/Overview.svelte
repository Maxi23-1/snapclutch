<script lang="ts">
  // The strip with the whole project, which is also the scroll bar.
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { drawOverview, prepare, readTheme } from "./draw";
  import { editor } from "./editor.svelte";
  import { forgetPaint, paintSoon } from "./frames";
  import { colourName } from "./palette";

  let { onwheel }: { onwheel: (event: WheelEvent) => void } = $props();

  const HEIGHT = 14;
  const { view } = editor;
  const picture = {};
  let canvas = $state<HTMLCanvasElement | null>(null);
  let width = $state(600);
  let held = $state(false);

  const whole = $derived(Math.max(editor.length, view.from + view.seen, 1));
  const scale = $derived(width / whole);
  const all = $derived(view.from < 0.001 && view.seen >= whole - 0.001);

  $effect(() => {
    const [node, project, w, length] = [canvas, editor.project, width, whole];
    if (!node || !project) return;
    const rows = [...project.pictures.map((track) => ({ clips: track.clips, color: "--layer" })).reverse(), ...project.sounds.map((track) => ({ clips: track.clips, color: colourName(track.color) }))];
    paintSoon(picture, () => drawOverview(prepare(node, w, HEIGHT), readTheme(), rows, length, w, HEIGHT));
  });
  onDestroy(() => forgetPaint(picture));

  function hold(event: PointerEvent) {
    if (event.button > 1) return;
    event.preventDefault();
    const node = event.currentTarget as HTMLElement;
    const { left } = node.getBoundingClientRect();
    // Held where it is grabbed. A press next to it brings it there first.
    const [length, seen] = [whole, view.seen];
    const moment = ((event.clientX - left) / width) * length;
    const inside = moment >= view.from && moment <= view.from + seen;
    const grip = inside ? moment - view.from : seen / 2;
    if (inside) view.stop();
    else view.push((moment - grip - view.from) * view.scale, true);
    held = true;
    const move = (event: PointerEvent) => {
      if (Math.abs(event.movementX) + Math.abs(event.movementY)) view.scroll(((event.clientX - left) / width) * length - grip);
    };
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", () => (node.removeEventListener("pointermove", move), (held = false)), { once: true });
  }
</script>

<div class={["strip", { held, all }]} role="scrollbar" aria-controls="lanes" aria-valuenow={Math.round(view.from)} aria-label={t("editor.overview")} tabindex="-1" bind:clientWidth={width} onpointerdown={hold} {onwheel}>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  <span class="window" style:transform="translateX({view.from * scale}px)" style:width="{Math.max(16, view.seen * scale)}px"></span>
</div>

<style>
  .strip {
    position: relative;
    flex: none;
    height: 14px;
    margin: 6px 12px 8px 132px;
    border-radius: 4px;
    background: var(--card);
    overflow: hidden;
    outline: none;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    opacity: 0.5;
  }
  .window {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 4px;
    background: color-mix(in srgb, var(--text) 12%, transparent);
    box-shadow: inset 0 0 0 1.5px var(--faint);
    transition: background var(--quick);
  }
  .strip:hover .window,
  .held .window {
    background: color-mix(in srgb, var(--text) 24%, transparent);
  }
  /* Nothing to scroll: a frame around everything would only be noise. */
  .all .window {
    opacity: 0;
  }
</style>
