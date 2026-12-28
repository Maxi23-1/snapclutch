<script lang="ts">
  // The shape of the finished video, and turning a wide one into a tall one.
  import Icon from "../../components/Icon.svelte";
  import Num from "../../components/Num.svelte";
  import Segments from "../../components/Segments.svelte";
  import Select from "../../components/Select.svelte";
  import { number, t } from "../../lib/i18n.svelte";
  import { keysOf, run } from "../commands";
  import { editor } from "../editor.svelte";
  import { mediaOf } from "../scene";
  import { ui } from "../ui.svelte";
  import { SHAPES, even, shapeOf, upright, type Upright } from "../upright";
  import Amount from "./Amount.svelte";
  import Colour from "./Colour.svelte";
  import Line from "./Line.svelte";
  import Part from "./Part.svelte";

  const canvas = $derived(editor.project!.canvas);
  const RATES = [24, 25, 30, 50, 60, 120, 144];
  const background = $derived(canvas.background === "blur" ? "blur" : "colour");
  const set = (change: Partial<typeof canvas>, done = true) => editor.patch({ canvas: { ...canvas, ...change } }, done);
  /** Only a recording that is wider than tall has something to gain. */
  const wide = $derived(editor.ground?.clips.some((clip) => {
    const media = mediaOf(clip, editor.media);
    return media && media.width > media.height;
  }));
  const WAYS: Upright[] = ["fill", "blur", "camera"];
  const make = (how: Upright) => (how === "camera" ? (ui.camera = true) : editor.commit(upright(editor.project!, how, editor.media)));
</script>

<Part id="canvas" title={t("editor.shape")}>
  <div class="shapes" role="radiogroup" aria-label={t("editor.shape")}>
    {#each SHAPES as { id, ratio } (id)}
      {#if ratio}<button role="radio" aria-checked={shapeOf(canvas) === id} onclick={() => editor.setShape(id)}><i style:aspect-ratio={ratio} style:width={ratio >= 1 ? "26px" : undefined} style:height={ratio < 1 ? "26px" : undefined}></i><span class="num">{id}</span></button>{/if}
    {/each}
  </div>
  <Line label={t("editor.pixels")}>
    <div class="size"><Num value={canvas.width} min={64} max={7680} step={2} label={t("editor.width")} width={76} onchange={(width) => set({ width: even(width) })} /><span class="faint">×</span><Num value={canvas.height} min={64} max={7680} step={2} label={t("editor.height")} width={76} onchange={(height) => set({ height: even(height) })} /></div>
  </Line>
  <Line label={t("editor.frameRate")}><Select value={canvas.fps} label={t("editor.frameRate")} options={[...new Set([...RATES, canvas.fps])].sort((a, b) => a - b).map((value) => ({ value, label: number(value, 2) }))} onchange={(fps) => set({ fps })} /></Line>
</Part>
{#if wide}
  <Part id="upright" title={t("editor.upright")}>
    <div class="ways">
      {#each WAYS as how (how)}
        <button onclick={() => make(how)}>
          <span class={["sketch", how]} aria-hidden="true"><i></i><b></b></span>
          <strong>{t(`editor.upright.${how}`)}</strong>
        </button>
      {/each}
    </div>
  </Part>
{/if}
<Part id="background" title={t("editor.background")}>
  <div class="behind"><Segments value={background} label={t("editor.background")} options={[{ value: "colour", label: t("editor.colour") }, { value: "blur", label: t("editor.blurred") }]} onchange={(value) => set({ background: value === "blur" ? "blur" : "#000000" })} /></div>
  {#if background === "colour"}<Colour label={t("editor.colour")} value={canvas.background} onchange={(color, done) => set({ background: color }, done)} />
  {:else}
    <Amount label={t("editor.strength")} value={canvas.blur} min={0} max={1} unit="%" times={100} reset={0.5} oninput={(blur, done) => set({ blur }, done)} />
    <p class="faint minor">{t("editor.blurredAbout")}</p>
  {/if}
</Part>
<div class="keys"><button class="btn bare" onclick={() => run("keys")}><Icon name="keyboard" size={17} />{t("keys.title")}<span class="faint">{keysOf("keys")}</span></button></div>

<style>
  .shapes {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
    margin-bottom: 6px;
  }
  .shapes button {
    display: grid;
    grid-template-rows: 30px auto;
    place-items: center;
    gap: 5px;
    padding: 9px 0 7px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--dim);
    font-size: 13px;
    font-weight: 600;
  }
  .shapes button:hover {
    background: var(--raised);
  }
  .shapes button[aria-checked="true"] {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .shapes i {
    display: block;
    border: 1.6px solid currentcolor;
    border-radius: 3px;
  }
  .behind {
    padding: 3px 0 5px;
  }
  .size {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .ways {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
    margin-bottom: 6px;
  }
  .ways button {
    display: grid;
    justify-items: center;
    align-content: start;
    gap: 8px;
    padding: 12px 4px 9px;
    border-radius: var(--r1);
    background: var(--card);
    font-size: 12.5px;
    text-align: center;
  }
  .ways button:hover {
    background: var(--raised);
  }
  .ways strong {
    max-width: 100%;
    font-weight: 600;
    hyphens: auto;
    overflow-wrap: break-word;
    line-height: 1.25;
  }
  /* A tall frame with what each way does to the wide picture. */
  .sketch {
    position: relative;
    width: 33px;
    height: 58px;
    border-radius: 4px;
    background: var(--hover);
    overflow: hidden;
  }
  .sketch i,
  .sketch b {
    position: absolute;
    background: var(--dim);
  }
  .fill i {
    inset: 0;
  }
  .fill b {
    inset: 34px 12px 0;
    border-radius: 9px 9px 0 0;
    background: var(--text);
  }
  .blur i {
    inset: 20px 0;
  }
  .blur b {
    inset: 28px 14px 20px;
    border-radius: 3px 3px 0 0;
    background: var(--text);
  }
  .camera i {
    inset: 22px 0 0;
  }
  .camera b {
    inset: 5px 9px auto;
    height: 17px;
    border-radius: 9px 9px 0 0;
    background: var(--text);
  }
  .keys {
    padding: 10px 0 16px;
    margin-inline-start: -13px;
  }
</style>
