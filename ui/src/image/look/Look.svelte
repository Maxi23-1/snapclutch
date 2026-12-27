<script lang="ts">
  // How the chosen thing looks, or the next one that the tool makes. Without either it is about the picture.
  import Icon from "../../components/Icon.svelte";
  import Segments from "../../components/Segments.svelte";
  import Select from "../../components/Select.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import Amount from "../../editor/details/Amount.svelte";
  import Line from "../../editor/details/Line.svelte";
  import Part from "../../editor/details/Part.svelte";
  import { fontLabel, fontNames, hasWeights } from "../../editor/fonts";
  import type { Blend } from "../../lib/api";
  import { call } from "../../lib/bridge";
  import { t } from "../../lib/i18n.svelte";
  import { attempt } from "../../lib/state.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { commandOf, item as menuItem, keysOf, run, canRun, type CommandId } from "../commands";
  import { ARROWS, BUBBLES, FORMS, STEPS, make, type Arrow, type Bubble, type Dash, type Form, type Item, type Picture, type Text } from "../sheet";
  import { studio } from "../studio.svelte";
  import { SOFT, isDrawing } from "../styles";
  import { openMenu } from "../../lib/menu.svelte";
  import Choice from "./Choice.svelte";
  import CropPart from "./CropPart.svelte";
  import Light from "./Light.svelte";
  import Sample from "./Sample.svelte";
  import SheetPart from "./SheetPart.svelte";
  import Swatches from "./Swatches.svelte";

  const { options } = $derived(studio);
  const item = $derived(studio.picked[0] ?? studio.sample);
  const several = $derived(studio.picked.length > 1);
  const kinds = $derived(new Set(studio.picked.map((one) => one.kind)));
  /** What all of them have can be changed together. */
  const has = (name: string) => (several ? studio.picked.every((one) => name in one) : !!item && name in item);
  const read = <T,>(name: string): T => (item as unknown as Record<string, T>)[name];
  const alike = $derived(!several || kinds.size === 1);

  const set = (change: object, done = true) => studio.restyle(change as Partial<Item>, done);
  const words = $derived(item && has("letters") ? (item as Text) : null);
  const picture = $derived(alike && item?.kind === "picture" ? (item as Picture) : null);

  const DASHES: Dash[] = ["solid", "dashed", "dotted"];
  const WEIGHTS = [300, 400, 500, 600, 700, 800, 900];
  const BLENDS: Blend[] = ["normal", "multiply", "screen", "overlay", "softLight", "lighten", "darken", "difference", "add"];
  const most = $derived(Math.round(60 * studio.unit));

  const line = (look: Arrow): Item => make("line", { look, x: 9, y: 9, width: 40, height: 24, natural: [40, 24], points: [0, 24, 40, 0], size: look === "block" ? 3.4 : 3.2, color: "#ff3b30" });
  const form = (form: Form): Item => make("shape", { form, x: 11, y: 10, width: 22, height: 22, size: 2, corners: 3, stroke: "#ff3b30" });
  const bubble = (look: Bubble["look"]): Item => make("bubble", { look, x: 12, y: 8, width: 34, height: 19, size: 1.6, tail: [0.15, 1.6], letters: 1 });
  const step = (look: (typeof STEPS)[number]): Item => make("step", { look, x: 9, y: 8, width: 26, height: 26, number: 1 });

  const canPaint = $derived(has("color") && !(alike && (item?.kind === "hide" && item.look !== "cover")) && item?.kind !== "bubble");
  const ARRANGE: CommandId[][] = [["alignLeft", "alignCenter", "alignRight", "alignTop", "alignMiddle", "alignBottom"], ["front", "forward", "backward", "back", "flipX", "flipY"]];
</script>

{#snippet button(id: CommandId)}
  {const { icon, label } = $derived(commandOf(id))}
  <button class="btn icon bare" aria-label={t(label)} disabled={!canRun(id)} {@attach tip(t(label), keysOf(id))} onclick={() => run(id)}><Icon name={icon!} size={17} /></button>
{/snippet}
{#snippet dash(value: Dash)}<svg width="34" height="12" viewBox="0 0 34 12"><line x1="3" x2="31" y1="6" y2="6" stroke="currentColor" stroke-width="3" stroke-linecap={value === "dotted" ? "round" : "butt"} stroke-dasharray={value === "dashed" ? "7 4" : value === "dotted" ? "0.1 6" : "none"} /></svg>{/snippet}

{#if studio.tool === "crop" && studio.crop}
  <CropPart />
{:else if !item}
  {#if studio.tool === "eraser"}
    <Part id="image.eraser" title={t("image.tool.eraser")}>
      <Line label={t("image.takes")}><Segments value={options.wholes} label={t("image.takes")} options={[{ value: false, label: t("image.parts") }, { value: true, label: t("image.wholes") }]} onchange={(wholes) => studio.set({ wholes })} /></Line>
      {#if !options.wholes}<Amount label={t("image.width")} value={Math.round(options.eraser * studio.unit)} min={4} max={Math.round(400 * studio.unit)} log step={1} unit="px" reset={Math.round(40 * studio.unit)} oninput={(value) => studio.set({ eraser: value / studio.unit })} />{/if}
      <p class="faint minor">{t("image.eraserAbout")}</p>
    </Part>
  {:else if studio.tool === "fill" || studio.tool === "cutout"}
    <Part id="image.fill" title={t(`image.tool.${studio.tool}`)}>
      {#if studio.tool === "fill"}<Swatches label={t("editor.colour")} value={options.fill} onchange={(fill) => fill && studio.set({ fill })} />{/if}
      <Amount label={t("image.tolerance")} value={options.tolerance} min={0} max={1} times={100} unit="%" reset={0.2} oninput={(tolerance) => studio.set({ tolerance })} />
      <Line label={t("image.everywhere")}><Toggle on={options.everywhere} label={t("image.everywhere")} onchange={(everywhere) => studio.set({ everywhere })} /></Line>
      <p class="faint minor">{t(studio.tool === "fill" ? "image.fillAbout" : "image.cutoutAbout")}</p>
    </Part>
  {:else if studio.tool === "area" || studio.tool === "lasso"}
    <Part id="image.area" title={t(`image.tool.${studio.tool}`)}>
      {#if studio.area}
        <div class="buttons">
          {#each ["copy", "cut", "lift", "delete"] as const as id (id)}<button class="btn" onclick={() => run(id)}><Icon name={commandOf(id).icon!} size={17} />{t(commandOf(id).label)}</button>{/each}
        </div>
      {/if}
      <p class="faint minor">{t("image.areaAbout")}</p>
    </Part>
  {:else if studio.tool === "picker"}
    <Part id="image.picker" title={t("image.tool.picker")}><p class="faint minor">{t("image.pickerAbout")}</p></Part>
  {/if}
  {#if studio.ground}<Light picture={studio.ground} />{/if}
  <SheetPart />
{:else}
  <Part id="image.look" title={several ? studio.chosenName : studio.picked.length ? t(`image.kind.${item.kind}`) : t(`image.tool.${studio.tool}`)}>
    {#if alike && item.kind === "line" && item.look !== "line"}
      <Choice wide label={t("image.arrowKind")} value={item.look} options={ARROWS.map((value) => ({ value, label: t(`image.arrow.${value}`) }))} onchange={(look) => set({ look })}>{#snippet picture(look)}<Sample item={line(look)} />{/snippet}</Choice>
    {:else if alike && item.kind === "shape"}
      <Choice label={t("image.form")} value={item.form} options={FORMS.map((value) => ({ value, label: t(`image.form.${value}`) }))} onchange={(form) => set({ form })}>{#snippet picture(value)}<Sample item={form(value)} width={44} />{/snippet}</Choice>
    {:else if alike && item.kind === "bubble"}
      <Choice wide label={t("image.form")} value={item.look} options={BUBBLES.map((value) => ({ value, label: t(`image.bubble.${value}`) }))} onchange={(look) => set({ look })}>{#snippet picture(look)}<Sample item={bubble(look)} />{/snippet}</Choice>
    {:else if alike && item.kind === "step"}
      <Choice label={t("image.form")} value={item.look} options={STEPS.map((value) => ({ value, label: t(`image.step.${value}`) }))} onchange={(look) => set({ look })}>{#snippet picture(look)}<Sample item={step(look)} width={44} />{/snippet}</Choice>
    {:else if alike && item.kind === "hide"}
      <div class="across"><Segments value={item.look} label={t("image.hideKind")} options={(["pixels", "blur", "cover"] as const).map((value) => ({ value, label: t(`image.hide.${value}`) }))} onchange={(look) => set({ look })} /></div>
    {/if}
    {#if alike && (item.kind === "hide" || item.kind === "spotlight")}
      <Line label={t("image.form")}><Segments value={item.form} label={t("image.form")} options={[{ value: "rect", label: t("image.form.rect"), icon: "rect" }, { value: "ellipse", label: t("image.form.ellipse"), icon: "ellipse" }]} onchange={(form) => set({ form })} /></Line>
    {/if}

    {#if words && studio.picked.length === 1}
      <textarea class="field" rows="2" value={words.text} aria-label={t("editor.text")} placeholder={t("editor.typeHere")} spellcheck="false" oninput={(event) => set({ text: event.currentTarget.value }, false)} onblur={() => studio.settle()}></textarea>
    {/if}
    {#if canPaint}<Swatches label={t("editor.colour")} value={read<string>("color")} onchange={(color, done) => color && studio.paint(color, done)} />{/if}
    {#if has("stroke") && item.kind !== "bubble" && item.kind !== "picture"}
      <Swatches label={t("image.edge")} none value={read<string | null>("stroke")} onchange={(stroke, done) => (set({ stroke }, done), stroke && done && studio.used(stroke))} />
      <Swatches label={t("image.fill")} none value={read<string | null>("fill")} onchange={(fill, done) => (set({ fill }, done), fill && done && studio.used(fill))} />
    {/if}
    {#if has("size") && !(has("stroke") && read("stroke") === null)}
      <Amount label={t(item.kind === "stroke" || item.kind === "line" ? "image.width" : "image.edgeWidth")} value={read<number>("size")} min={1} max={Math.max(most, item.kind === "stroke" ? most * 2 : 0)} step={0.5} log digits={0} unit="px" oninput={(size, done) => set({ size: Math.round(size) }, done)} />
    {/if}
    {#if has("dash") && !(has("stroke") && read("stroke") === null) && !(item.kind === "line" && (item.look === "sharp" || item.look === "block" || item.look === "hand"))}
      <Line label={t("image.dash")}>
        <div class="dashes" role="radiogroup" aria-label={t("image.dash")}>{#each DASHES as value (value)}<button role="radio" aria-checked={read("dash") === value} aria-label={t(`image.dash.${value}`)} {@attach tip(t(`image.dash.${value}`))} onclick={() => set({ dash: value })}>{@render dash(value)}</button>{/each}</div>
      </Line>
    {/if}
    {#if has("corners") && !(item.kind === "shape" && (item.form === "ellipse" || item.form === "heart")) && !(item.kind === "spotlight" && item.form === "ellipse")}
      <Amount label={t("image.corners")} value={read<number>("corners")} min={0} max={Math.round(200 * studio.unit)} step={1} unit="px" reset={0} oninput={(corners, done) => set({ corners }, done)} />
    {/if}
    {#if alike && item.kind === "hide" && item.look !== "cover"}<Amount label={t("editor.strength")} value={item.strength} min={0} max={1} times={100} unit="%" reset={0.4} oninput={(strength, done) => set({ strength }, done)} />{/if}
    {#if alike && item.kind === "hide"}<p class="faint minor safe"><Icon name="lock" size={14} />{t("image.hideAbout")}</p>{/if}
    {#if alike && item.kind === "spotlight"}<Amount label={t("image.dim")} value={item.dim} min={0.1} max={0.95} times={100} unit="%" reset={0.6} oninput={(dim, done) => studio.picked.length ? studio.edit(studio.items.filter((one) => one.kind === "spotlight").map((one) => one.id), (one) => ({ ...one, dim }) as Item, done) : set({ dim }, done)} />{/if}
    {#if alike && item.kind === "magnifier"}<Amount label={t("image.zoom")} value={item.zoom} min={1.25} max={8} step={0.05} unit="×" reset={2} digits={1} oninput={(zoom, done) => set({ zoom }, done)} />{/if}
    {#if alike && item.kind === "step" && studio.picked.length === 1}<Amount label={t("image.number")} value={item.number} min={0} max={99} step={1} oninput={(number, done) => set({ number }, done)} />{/if}
    {#if alike && item.kind === "stroke" && !studio.picked.length}
      <Amount label={t("image.calm")} value={options.calm} min={0} max={1} times={100} unit="%" reset={0.45} oninput={(calm) => studio.set({ calm })} />
      {#if item.brush === "pen"}<Line label={t("image.varies")}><Toggle on={options.varies} label={t("image.varies")} onchange={(varies) => studio.set({ varies })} /></Line>{/if}
    {/if}
    {#if alike && item.kind === "sticker" && !studio.picked.length}<p class="faint minor">{t("image.stickerAbout")}</p>{/if}
    {#if picture?.credit && studio.picked.length === 1}
      <div class="credit minor"><span class="dim">{[picture.credit.author, picture.credit.license, picture.credit.source].filter(Boolean).join(" · ")}</span><button class="btn icon bare" aria-label={t("discover.website")} {@attach tip(t("discover.website"))} onclick={() => attempt(call("open_link", { url: picture.credit!.page }))}><Icon name="external" size={15} /></button></div>
    {/if}
  </Part>

  {#if words}
    <Part id="image.words" title={t("image.letters")}>
      <div class="row fonts">
        <span class="grow"><Select value={words.font} label={t("editor.font")} options={fontNames().map((value) => ({ value, label: fontLabel(value) }))} onchange={(font) => set({ font })} /></span>
        <button class={["btn icon", { on: words.italic }]} aria-pressed={words.italic} aria-label={t("editor.italic")} {@attach tip(t("editor.italic"))} onclick={() => set({ italic: !words.italic })}><i>I</i></button>
      </div>
      {#if hasWeights(words.font)}<Line label={t("editor.weight")}><Select value={words.weight} label={t("editor.weight")} options={WEIGHTS.map((value) => ({ value, label: t(`editor.weight.${value}` as "editor.weight.400") }))} onchange={(weight) => set({ weight })} /></Line>{/if}
      <Amount label={t("editor.size")} value={words.letters} min={8} max={Math.round(320 * studio.unit)} log step={1} digits={0} unit="px" oninput={(letters, done) => set({ letters: Math.round(letters) }, done)} />
      <Line label={t("editor.align")}><Segments value={words.align} label={t("editor.align")} options={(["start", "center", "end"] as const).map((value) => ({ value, label: t(`editor.align.${value}`), icon: ({ start: "textStart", center: "textCenter", end: "textEnd" } as const)[value] }))} onchange={(align) => set({ align })} /></Line>
      {#if item.kind === "bubble"}
        <Swatches label={t("editor.colour")} value={words.color} onchange={(color, done) => color && set({ color }, done)} />
        <Swatches label={t("image.fill")} none value={item.fill} onchange={(fill, done) => set({ fill }, done)} />
        <Swatches label={t("image.edge")} none value={item.stroke} onchange={(stroke, done) => set({ stroke }, done)} />
      {/if}
      <Amount label={t("editor.outline")} value={words.outline} min={0} max={1} times={100} unit="%" reset={0} oninput={(outline, done) => set({ outline }, done)} />
      {#if words.outline}<Swatches label={t("editor.outlineColour")} value={words.outlineColor} onchange={(outlineColor, done) => outlineColor && set({ outlineColor }, done)} />{/if}
      {#if item.kind === "text"}<Swatches label={t("editor.box")} none value={words.boxColor} onchange={(boxColor, done) => set({ boxColor }, done)} />{/if}
      <Amount label={t("editor.lineHeight")} value={words.lineHeight} min={0.7} max={2.5} times={100} digits={0} unit="%" reset={1.2} oninput={(lineHeight, done) => set({ lineHeight }, done)} />
      <Amount label={t("editor.letterSpacing")} value={words.letterSpacing} min={-0.1} max={0.6} times={100} digits={0} unit="%" reset={0} oninput={(letterSpacing, done) => set({ letterSpacing }, done)} />
    </Part>
  {/if}

  {#if picture && studio.picked.length === 1}<Light {picture} />{/if}

  {#if item.kind !== "hide" && item.kind !== "spotlight"}
    <Part id="image.effects" title={t("image.shine")} closed={!studio.picked.length}>
      <Line label={t("editor.shadow")}><Toggle on={!!item.shadow} label={t("editor.shadow")} onchange={(on) => set({ shadow: on ? { ...SOFT, blur: SOFT.blur * studio.unit, distance: SOFT.distance * studio.unit } : null })} /></Line>
      {#if item.shadow}
        {const shadow = $derived(item.shadow)}
        <Amount label={t("image.shadowBlur")} value={shadow.blur} min={0} max={Math.round(80 * studio.unit)} step={1} unit="px" oninput={(blur, done) => set({ shadow: { ...shadow, blur } }, done)} />
        <Amount label={t("image.shadowFar")} value={shadow.distance} min={0} max={Math.round(60 * studio.unit)} step={1} unit="px" oninput={(distance, done) => set({ shadow: { ...shadow, distance } }, done)} />
        <Amount label={t("editor.strength")} value={shadow.opacity} min={0} max={1} times={100} unit="%" reset={0.45} oninput={(opacity, done) => set({ shadow: { ...shadow, opacity } }, done)} />
      {/if}
      {#if picture}
        <Swatches label={t("image.edge")} none value={picture.stroke} onchange={(stroke, done) => set({ stroke }, done)} />
      {/if}
      <Amount label={t("image.opacity")} value={item.opacity} min={0} max={1} times={100} unit="%" reset={1} oninput={(opacity, done) => set({ opacity }, done)} />
      {#if studio.picked.length}<Line label={t("image.blend")}><Select value={item.blend} label={t("image.blend")} options={BLENDS.map((value) => ({ value, label: t(`image.blend.${value}`) }))} onchange={studio.setBlend} /></Line>{/if}
    </Part>
  {/if}

  {#if studio.picked.length}
    <Part id="image.place" title={t("image.arrange")}>
      {#each ARRANGE as ids, index (index)}<div class="tools">{#each ids as id (id)}{@render button(id)}{/each}</div>{/each}
      <div class="buttons">
        <button class="btn" onclick={() => run("duplicate")}><Icon name="duplicate" size={17} />{t("editor.duplicate")}</button>
        <button class="btn icon" aria-label={t("action.more")} onclick={(event) => openMenu(event, () => (["copy", "cut", "group", "ungroup", "lock", "hideLayer", "spreadX", "spreadY"] as const).filter(canRun).map((id) => menuItem(id)), { end: true })}><Icon name="more" size={17} /></button>
        <button class="btn icon" aria-label={t("action.delete")} {@attach tip(t("action.delete"), "Delete")} onclick={() => run("delete")}><Icon name="trash" size={17} /></button>
      </div>
    </Part>
  {:else if isDrawing(studio.tool)}
    <p class="faint minor hint">{t(`image.hint.${studio.tool}`)}</p>
  {/if}
{/if}

<style>
  .across {
    padding: 4px 0 8px;
  }
  .across :global(> div) {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    width: 100%;
    text-align: center;
  }
  .across :global(button) {
    text-align: center;
    padding: 0 4px;
  }
  .dashes {
    display: flex;
    gap: 3px;
    padding: 2px;
    border-radius: calc(var(--r1) + 2px);
    background: var(--raised);
  }
  .dashes button {
    display: grid;
    place-items: center;
    width: 42px;
    height: calc(var(--control) - 6px);
    border-radius: var(--r1);
    color: var(--dim);
  }
  .dashes button[aria-checked="true"] {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  textarea {
    display: block;
    height: auto;
    min-height: 58px;
    margin: 4px 0 8px;
    padding-block: 8px;
    resize: vertical;
  }
  .fonts {
    gap: 6px;
    margin-bottom: 4px;
  }
  .on {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  i {
    font-family: Georgia, serif;
    font-size: 17px;
  }
  .tools {
    display: flex;
    justify-content: space-between;
    padding: 0 0 4px;
    margin-inline: -6px;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 6px 0 8px;
  }
  .buttons .btn:not(.icon) {
    flex: 1;
  }
  p {
    padding: 6px 0 8px;
  }
  .safe {
    display: flex;
    gap: 7px;
  }
  .safe :global(svg) {
    margin-top: 2px;
  }
  .hint {
    padding-block: 12px;
  }
  .credit {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
</style>
