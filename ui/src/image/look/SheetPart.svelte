<script lang="ts">
  // The canvas and what is around it.
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import Amount from "../../editor/details/Amount.svelte";
  import Line from "../../editor/details/Line.svelte";
  import Part from "../../editor/details/Part.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { studio } from "../studio.svelte";
  import Swatches from "./Swatches.svelte";

  const sheet = $derived(studio.sheet!);
  const frame = $derived(sheet.frame);
  const GROUNDS: string[][] = [
    ["#f9c635", "#ff7a45"], ["#ff5f6d", "#ffc371"], ["#f857a6", "#7b2ff7"], ["#4facfe", "#5b5bf0"], ["#43e97b", "#1fb5c9"], ["#a8c0ff", "#3f2b96"],
    ["#0f2027", "#2c5364"], ["#232526", "#50555c"], ["#fdfcfb", "#d9dde2"], ["#ff9a9e", "#fecfef", "#a1c4fd"], ["#101113"], ["#ffffff"],
  ];
  const cssOf = (colors: string[], angle = 135) => (colors.length === 1 ? colors[0] : `linear-gradient(${angle}deg, ${colors.join(", ")})`);
  const RATIOS: { value: number | null; label: string }[] = [{ value: null, label: "" }, { value: 16 / 9, label: "16:9" }, { value: 4 / 3, label: "4:3" }, { value: 1, label: "1:1" }, { value: 4 / 5, label: "4:5" }, { value: 9 / 16, label: "9:16" }];
  /** Read from a file, it may be off by the last digit. */
  const ratio = $derived(RATIOS.find((one) => one.value && frame?.ratio && Math.abs(one.value - frame.ratio) < 0.001)?.value ?? null);
</script>

<Part id="image.frame" title={t("image.frame")}>
  {#snippet end()}<Toggle on={!!frame} label={t("image.frame")} onchange={(on) => studio.setFrame(on ? {} : null)} />{/snippet}
  {#if frame}
    <div class="grounds" role="radiogroup" aria-label={t("editor.background")}>
      {#each GROUNDS as colors, index (index)}<button role="radio" aria-checked={frame.colors.join() === colors.join()} aria-label={colors.join(" ")} style:background={cssOf(colors)} onclick={() => studio.setFrame({ colors })}></button>{/each}
    </div>
    <Amount label={t("image.padding")} value={frame.padding} min={0} max={0.25} step={0.005} times={100} digits={0} unit="%" reset={0.07} oninput={(padding, done) => studio.setFrame({ padding }, done)} />
    <Amount label={t("image.corners")} value={frame.corners} min={0} max={0.06} step={0.001} times={1000} digits={0} reset={0.012} oninput={(corners, done) => studio.setFrame({ corners }, done)} />
    <Amount label={t("editor.shadow")} value={frame.shadow} min={0} max={1} times={100} unit="%" reset={0.5} oninput={(shadow, done) => studio.setFrame({ shadow }, done)} />
    {#if frame.colors.length > 1}<Amount label={t("image.angle")} value={frame.angle} min={0} max={360} step={5} unit="°" reset={135} oninput={(angle, done) => studio.setFrame({ angle }, done)} />{/if}
    <Line label={t("image.bar")}><div class="ratio"><Select value={frame.bar} label={t("image.bar")} options={(["none", "light", "dark"] as const).map((value) => ({ value, label: t(`image.bar.${value}`) }))} onchange={(bar) => studio.setFrame({ bar })} /></div></Line>
    <Line label={t("image.ratio")}><div class="ratio"><Select value={ratio} label={t("image.ratio")} options={RATIOS.map((one) => ({ ...one, label: one.label || t("image.ratioAuto") }))} onchange={(ratio) => studio.setFrame({ ratio })} /></div></Line>
  {:else}<p class="faint minor">{t("image.frameAbout")}</p>{/if}
</Part>
<Part id="image.sheet" title={t("image.sheet")}>
  <Line label={t("image.size")}><span class="num">{sheet.width} × {sheet.height}</span></Line>
  <Swatches label={t("editor.background")} none value={sheet.background} onchange={(color, done) => studio.setBackground(color, done)} />
  <div class="buttons">
    <button class="btn" onclick={() => (studio.sizing = "picture")}><Icon name="bigger" size={17} />{t("image.resize")}</button>
    <button class="btn" onclick={() => (studio.sizing = "canvas")}><Icon name="background" size={17} />{t("image.canvas")}</button>
  </div>
</Part>

<style>
  .grounds {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 7px;
    padding: 4px 0 8px;
  }
  .grounds button {
    aspect-ratio: 1.25;
    border-radius: var(--r1);
    box-shadow: inset 0 0 0 1px var(--edge);
    transition: transform var(--quick) var(--ease);
  }
  .grounds button:hover {
    transform: scale(1.06);
  }
  .grounds [aria-checked="true"] {
    box-shadow:
      0 0 0 2px var(--chrome),
      0 0 0 4px var(--accent-line);
  }
  .ratio {
    width: 130px;
  }
  .buttons {
    display: grid;
    gap: 6px;
    padding: 4px 0 8px;
  }
  p {
    padding-bottom: 6px;
  }
</style>
