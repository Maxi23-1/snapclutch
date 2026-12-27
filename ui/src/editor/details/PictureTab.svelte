<script lang="ts">
  // Where the selected pictures are, how they look, and how fast they go.
  import Icon, { type IconName } from "../../components/Icon.svelte";
  import Segments from "../../components/Segments.svelte";
  import Select from "../../components/Select.svelte";
  import type { Animated, Blend, PictureClip } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { editor } from "../editor.svelte";
  import { still } from "../scene";
  import Amount from "./Amount.svelte";
  import Colour from "./Colour.svelte";
  import Joint from "./Joint.svelte";
  import Keyed from "./Keyed.svelte";
  import Line from "./Line.svelte";
  import Part from "./Part.svelte";
  import Speed from "./Speed.svelte";
  import TextPart from "./TextPart.svelte";

  let { clip }: { clip: PictureClip } = $props();
  const { content } = $derived(clip);
  const isAdjust = $derived(content.type === "adjust");
  const isDrawn = $derived(content.type !== "media");

  const localOf = (clip: PictureClip) => Math.min(clip.length, Math.max(0, editor.now - clip.start));
  const move = (name: "x" | "y" | "scale" | "rotation" | "opacity") => (change: (animated: Animated, at: number) => Animated, done: boolean) =>
    editor.changePictures((one) => ({ ...one, [name]: change(one[name], localOf(one)) }), done);
  const set = (change: Partial<PictureClip>, done = true) => editor.changePictures((one) => ({ ...one, ...change }), done);
  const span = $derived({ start: clip.start, length: clip.length });

  const BLENDS: Blend[] = ["normal", "add", "screen", "lighten", "multiply", "darken", "overlay", "softLight", "difference"];
  const SIDES = ["left", "top", "right", "bottom"] as const;
  function crop(side: number, value: number, done: boolean) {
    editor.changePictures((one) => ({ ...one, crop: one.crop.with(side, Math.min(value, 0.98 - one.crop[(side + 2) % 4])) as PictureClip["crop"] }), done);
  }
  const middle = () => set({ x: still(0.5), y: still(0.5), scale: still(1), rotation: still(0) });
  const isPlain = $derived(["x", "y", "scale", "rotation"].every((name) => {
    const animated = clip[name as "x"];
    return !animated.keys.length && animated.value === { x: 0.5, y: 0.5, scale: 1, rotation: 0 }[name];
  }));
</script>

{#snippet flip(icon: IconName, name: "flipX" | "flipY", label: string)}
  <button class={["btn icon", { on: clip[name] }]} aria-pressed={clip[name]} aria-label={label} {@attach tip(label)} onclick={() => set({ [name]: !clip[name] })}><Icon name={icon} size={17} /></button>
{/snippet}

{#if editor.joint?.clip === clip.id}<Joint {clip} side={editor.joint.side} />{/if}
{#if content.type === "text"}<TextPart {clip} {content} />{/if}
{#if content.type === "solid"}<Part id="colour" title={t("editor.colour")}><Colour label={t("editor.colour")} value={content.color} onchange={(color, done) => set({ content: { type: "solid", color } }, done)} /></Part>{/if}

{#if isAdjust}
  <p class="dim about">{t("editor.adjustAbout")}</p>
{:else}
  <Part id="place" title={t("editor.place")}>
    {#snippet end()}
      {#if !isPlain}<button class="btn icon bare" aria-label={t("editor.resetPlace")} {@attach tip(t("editor.resetPlace"))} onclick={middle}><Icon name="reset" size={16} /></button>{/if}
    {/snippet}
    <Keyed label={t("editor.size")} animated={clip.scale} {...span} min={0.05} max={8} log times={100} unit="%" reset={1} onchange={move("scale")} />
    <Keyed label={t("editor.across")} animated={clip.x} {...span} min={-0.5} max={1.5} step={0.001} times={100} unit="%" reset={0.5} onchange={move("x")} />
    <Keyed label={t("editor.down")} animated={clip.y} {...span} min={-0.5} max={1.5} step={0.001} times={100} unit="%" reset={0.5} onchange={move("y")} />
    <Keyed label={t("editor.rotation")} animated={clip.rotation} {...span} min={-180} max={180} step={0.5} unit="°" reset={0} onchange={move("rotation")} />
    {#if !isDrawn}
      <Line label={t("editor.fit")}><Segments value={clip.fit} label={t("editor.fit")} options={(["contain", "cover", "stretch"] as const).map((value) => ({ value, label: t(`editor.fit.${value}`) }))} onchange={(fit) => set({ fit })} /></Line>
    {/if}
    <Line label={t("editor.mirror")}><div class="row pair">{@render flip("flipX", "flipX", t("editor.flipX"))}{@render flip("flipY", "flipY", t("editor.flipY"))}</div></Line>
  </Part>
  {#if content.type !== "text"}
    <Part id="crop" title={t("editor.crop")} closed>
      {#snippet end()}
        {#if clip.crop.some(Boolean)}<button class="btn icon bare" aria-label={t("editor.resetCrop")} {@attach tip(t("editor.resetCrop"))} onclick={() => set({ crop: [0, 0, 0, 0] })}><Icon name="reset" size={16} /></button>{/if}
      {/snippet}
      <div class="two">{#each SIDES as side, index (side)}<Amount label={t(`editor.side.${side}`)} value={clip.crop[index]} min={0} max={0.95} step={0.005} times={100} digits={0} unit="%" reset={0} oninput={(value, done) => crop(index, value, done)} />{/each}</div>
      <p class="faint minor">{t("editor.cropHint")}</p>
    </Part>
  {/if}
{/if}
<Part id="look" title={t("editor.look")}>
  <Keyed label={t("editor.opacity")} animated={clip.opacity} {...span} min={0} max={1} step={0.01} times={100} unit="%" reset={1} onchange={move("opacity")} />
  {#if !isAdjust}
    {#if content.type !== "text"}<Amount label={t("editor.corners")} value={clip.corners} min={0} max={1} step={0.01} times={100} unit="%" reset={0} oninput={(corners, done) => set({ corners }, done)} />{/if}
    <Line label={t("editor.blend")}><Select value={clip.blend} label={t("editor.blend")} options={BLENDS.map((value) => ({ value, label: t(`editor.blend.${value}`) }))} onchange={(blend) => set({ blend })} /></Line>
  {/if}
</Part>
{#if content.type === "media"}<Speed {clip} />{/if}

<style>
  .about {
    padding: 14px 0;
  }
  .pair {
    gap: 4px;
  }
  .on {
    background: var(--hover);
    box-shadow: inset 0 0 0 1.5px var(--dim);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: 18px;
  }
</style>
