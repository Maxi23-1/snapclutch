<script lang="ts">
  // What a text says and how it looks.
  import Segments from "../../components/Segments.svelte";
  import Select from "../../components/Select.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { PictureClip, TextContent } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { editor } from "../editor.svelte";
  import { fontLabel, fontNames, hasWeights } from "../fonts";
  import { MOTION_NAMES } from "../text";
  import Amount from "./Amount.svelte";
  import Colour from "./Colour.svelte";
  import Line from "./Line.svelte";
  import Part from "./Part.svelte";

  let { clip, content }: { clip: PictureClip; content: TextContent } = $props();

  const set = (change: Partial<TextContent>, done = true) => editor.changePictures((one) => (one.content.type === "text" ? { ...one, content: { ...one.content, ...change } } : one), done);
  const WEIGHTS = [300, 400, 500, 600, 700, 800, 900];

  function animate(animation: string | null) {
    set({ animation });
    // Best seen, not imagined.
    if (animation) editor.play(clip.start);
  }
</script>

<Part id="text" title={t("editor.text")}>
  <textarea class="field" rows="2" value={content.text} aria-label={t("editor.text")} placeholder={t("editor.typeHere")} spellcheck="false" oninput={(event) => editor.changePicture(clip.id, (one) => (one.content.type === "text" ? { ...one, content: { ...one.content, text: event.currentTarget.value } } : one), false)} onblur={() => editor.settle()}></textarea>
  <div class="row fonts">
    <span class="grow"><Select value={content.font} label={t("editor.font")} options={fontNames().map((value) => ({ value, label: fontLabel(value) }))} onchange={(font) => set({ font })} /></span>
    <button class={["btn icon", { on: content.italic }]} aria-pressed={content.italic} aria-label={t("editor.italic")} {@attach tip(t("editor.italic"))} onclick={() => set({ italic: !content.italic })}><i>I</i></button>
  </div>
  {#if hasWeights(content.font)}<Line label={t("editor.weight")}><Select value={content.weight} label={t("editor.weight")} options={WEIGHTS.map((value) => ({ value, label: t(`editor.weight.${value}` as "editor.weight.400") }))} onchange={(weight) => set({ weight })} /></Line>{/if}
  <Amount label={t("editor.size")} value={content.size} min={0.015} max={0.6} log times={100} digits={1} unit="%" reset={0.09} oninput={(size, done) => set({ size }, done)} />
  <Colour label={t("editor.colour")} value={content.color} onchange={(color, done) => set({ color }, done)} />
  <Line label={t("editor.animation")}><Select value={content.animation} label={t("editor.animation")} options={[{ value: null, label: t("editor.motion.none") }, ...MOTION_NAMES.map((value) => ({ value, label: t(`editor.motion.${value}` as "editor.motion.pop") }))]} onchange={animate} /></Line>
</Part>
<Part id="textlook" title={t("editor.textLook")}>
  <Amount label={t("editor.outline")} value={content.outline} min={0} max={1} times={100} unit="%" reset={0} oninput={(outline, done) => set({ outline }, done)} />
  {#if content.outline}<Colour label={t("editor.outlineColour")} value={content.outlineColor} onchange={(outlineColor, done) => set({ outlineColor }, done)} />{/if}
  <Amount label={t("editor.shadow")} value={content.shadow} min={0} max={1} times={100} unit="%" reset={0} oninput={(shadow, done) => set({ shadow }, done)} />
  <Line label={t("editor.box")}><Toggle on={content.boxColor !== null} label={t("editor.box")} onchange={(on) => set({ boxColor: on ? "#101113" : null })} /></Line>
  {#if content.boxColor !== null}<Colour label={t("editor.boxColour")} value={content.boxColor} onchange={(boxColor, done) => set({ boxColor }, done)} />{/if}
  <Line label={t("editor.align")}><Segments value={content.align} label={t("editor.align")} options={(["start", "center", "end"] as const).map((value) => ({ value, label: t(`editor.align.${value}`) }))} onchange={(align) => set({ align })} /></Line>
  <Amount label={t("editor.letterSpacing")} value={content.letterSpacing} min={-0.1} max={0.6} times={100} digits={0} unit="%" reset={0} oninput={(letterSpacing, done) => set({ letterSpacing }, done)} />
  <Amount label={t("editor.lineHeight")} value={content.lineHeight} min={0.7} max={2.5} times={100} digits={0} unit="%" reset={1.1} oninput={(lineHeight, done) => set({ lineHeight }, done)} />
</Part>

<style>
  textarea {
    height: auto;
    min-height: 58px;
    padding-block: 8px;
    resize: vertical;
    display: block;
  }
  .fonts {
    margin: 8px 0 2px;
    gap: 6px;
  }
  .fonts :global(.grow > button) {
    width: 100%;
  }
  .on {
    background: var(--hover);
    box-shadow: inset 0 0 0 1.5px var(--dim);
  }
  i {
    font-family: Georgia, serif;
    font-size: 17px;
  }
</style>
