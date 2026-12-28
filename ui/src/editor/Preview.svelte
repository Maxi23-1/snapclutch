<script lang="ts">
  // The picture in the middle, with everything that plays it.
  import { onMount } from "svelte";
  import Icon, { type IconName } from "../components/Icon.svelte";
  import { t } from "../lib/i18n.svelte";
  import { openMenu } from "../lib/menu.svelte";
  import { tip } from "../lib/tip.svelte";
  import { catalog } from "./catalog.svelte";
  import { clockLabel } from "./draw";
  import { editor } from "./editor.svelte";
  import { keysOf } from "./commands";
  import Handles from "./Handles.svelte";
  import { player } from "./player.svelte";
  import { ui } from "./ui.svelte";
  import { SHAPES, shapeOf } from "./upright";

  let room = $state({ width: 0, height: 0 });
  let safe = $state(false);
  let stage = $state<HTMLElement | null>(null);
  let full = $state(false);

  const canvas = $derived(editor.project!.canvas);
  /** As large as the room allows. */
  const size = $derived.by(() => {
    const by = Math.min(room.width / canvas.width, room.height / canvas.height);
    return { width: Math.max(1, Math.floor(canvas.width * by)), height: Math.max(1, Math.floor(canvas.height * by)) };
  });
  const isTall = $derived(canvas.height > canvas.width);

  function draw(node: HTMLCanvasElement) {
    let gone = false;
    catalog.load().then((all) => !gone && player.open(node, all));
    return () => {
      gone = true;
      player.close();
    };
  }
  $effect(() => player.resize(size.width * devicePixelRatio, size.height * devicePixelRatio));
  $effect(() => {
    void [editor.now, editor.peek, editor.playing, editor.typing, editor.clips, editor.project, editor.winding];
    player.paint();
  });
  // Only shaders that are new take time, so it is fine to look after every change.
  $effect(() => {
    void editor.project;
    player.prepare();
  });

  const measure = (node: HTMLElement) => {
    const watcher = new ResizeObserver(() => (room = { width: node.clientWidth - 2, height: node.clientHeight - 2 }));
    watcher.observe(node);
    return () => watcher.disconnect();
  };

  onMount(() => {
    const look = () => (full = document.fullscreenElement === stage);
    document.addEventListener("fullscreenchange", look);
    return () => document.removeEventListener("fullscreenchange", look);
  });
  ui.fullscreen = () => {
    if (document.fullscreenElement) document.exitFullscreen();
    else stage?.requestFullscreen().catch(() => {});
  };

  const shapes = () => SHAPES.map((shape) => ({ label: t(`shape.${shape.id}`), note: shape.id === "own" ? "" : shape.id, checked: shapeOf(canvas) === shape.id, run: () => (shape.id === "own" ? (editor.select([]), (editor.tab = "canvas")) : editor.setShape(shape.id)) }));
</script>

{#snippet button(icon: IconName, label: string, keys: string, run: () => void, on = false)}
  <button class={["btn icon bare", { on }]} aria-label={label} aria-pressed={on || undefined} disabled={editor.empty} {@attach tip(label, keys)} onclick={(event) => (event.currentTarget.blur(), run())}><Icon name={icon} size={17} /></button>
{/snippet}

<section bind:this={stage} class={{ full }} data-tour="preview">
  <div class="room" {@attach measure}>
    {#key player.attempt}<canvas {@attach draw} aria-label={t("editor.preview")} style:width="{size.width}px" style:height="{size.height}px" class={{ gone: player.lost || player.broken }}></canvas>{/key}
    <Handles width={size.width} height={size.height} safe={safe && isTall} />
    {#if player.broken}
      <p class="over">{t("editor.noGraphics")}</p>
    {:else if player.lost}
      <p class="over"><span class="spin"><Icon name="reset" size={15} /></span>{t("editor.lostGraphics")}</p>
    {:else if player.missing?.gone}
      <p class="over"><Icon name="warning" size={15} />{player.missing.name}: {t("error.missing")}</p>
    {:else if player.missing}
      <p class="over"><span class="spin"><Icon name="reset" size={15} /></span>{t("editor.notReady", { name: player.missing.name })}</p>
    {/if}
  </div>
  <div class="bar">
    <div class="time num" dir="ltr"><strong>{clockLabel(editor.now, 0.01)}</strong><span class="faint">{clockLabel(editor.length, 0.1)}</span></div>
    <div class="transport" dir="ltr">
      {@render button("toStart", t("editor.previousCut"), keysOf("previousCut"), () => editor.jump(-1))}
      {@render button("frameBack", t("player.frameBack"), keysOf("frameBack"), () => editor.step(-1))}
      <button class="play" aria-label={editor.playing ? t("player.pause") : t("player.play")} disabled={editor.empty} data-tour="play" {@attach tip(editor.playing ? t("player.pause") : t("player.play"), "Space")} onclick={(event) => (event.currentTarget.blur(), editor.playPause())}><Icon name={editor.playing || editor.winding ? "pause" : "play"} size={20} /></button>
      {@render button("frameNext", t("player.frameNext"), keysOf("frameNext"), () => editor.step(1))}
      {@render button("toEnd", t("editor.nextCut"), keysOf("nextCut"), () => editor.jump(1))}
    </div>
    <div class="right">
      {#if isTall}{@render button("phone", t("editor.safe"), "", () => (safe = !safe), safe)}{/if}
      {@render button("loop", t("player.loop"), keysOf("loop"), () => (editor.looping = !editor.looping), editor.looping)}
      <button class="shape num" aria-label={t("editor.shape")} {@attach tip(t("editor.shape"))} onclick={(event) => openMenu(event, shapes, { end: true })}>{shapeOf(canvas) === "own" ? t("shape.own") : shapeOf(canvas)}<Icon name="chevron" size={14} /></button>
      {@render button(full ? "smaller" : "fullscreen", t("player.fullscreen"), keysOf("fullscreen"), ui.fullscreen)}
    </div>
  </div>
</section>

<style>
  section {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--stage);
    container: stage / inline-size;
  }
  .room {
    position: relative;
    flex: 1;
    display: grid;
    place-items: center;
    min-height: 0;
    margin: 14px 16px 4px;
    /* A picture larger than the video has its handles far outside. */
    overflow: clip;
    overflow-clip-margin: 13px;
  }
  .full .room {
    margin: 0;
  }
  canvas {
    display: block;
    background: #000;
  }
  /* The browser would draw a sad face. */
  .gone {
    visibility: hidden;
  }
  .bar {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    flex: none;
    height: 50px;
    padding-inline: 14px 8px;
  }
  .time {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 13.5px;
  }
  .time strong {
    font-size: 16px;
    font-weight: 660;
  }
  .transport,
  .right {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .right {
    justify-content: flex-end;
  }
  .play {
    display: grid;
    place-items: center;
    width: 40px;
    height: 36px;
    margin-inline: 4px;
    border-radius: var(--r1);
    background: var(--raised);
    transition: background var(--quick);
  }
  .play:hover {
    background: var(--hover);
  }
  .play:disabled {
    opacity: 0.45;
    pointer-events: none;
  }
  .right .on {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .shape {
    display: flex;
    align-items: center;
    gap: 4px;
    height: var(--control);
    padding-inline: 9px 5px;
    border-radius: var(--r1);
    color: var(--dim);
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
  }
  .shape:hover {
    background: var(--raised);
    color: var(--text);
  }
  .over {
    position: absolute;
    bottom: 12px;
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 90%;
    padding: 6px 12px;
    border-radius: var(--r1);
    background: rgb(10 11 12 / 0.8);
    color: #fff;
    font-size: 13.5px;
    pointer-events: none;
  }
  .spin {
    animation: spin 1.2s linear infinite;
  }
  @container stage (max-width: 520px) {
    .time span {
      display: none;
    }
  }
  /* What is also on the right, or on a key, makes room first. */
  @container stage (max-width: 460px) {
    .shape {
      display: none;
    }
  }
  @container stage (max-width: 400px) {
    .transport .btn:is(:first-child, :last-child) {
      display: none;
    }
    .bar {
      padding-inline: 10px 4px;
    }
  }
</style>
