<script lang="ts">
  // Which part of the picture is kept.
  import Icon from "../../components/Icon.svelte";
  import Num from "../../components/Num.svelte";
  import Line from "../../editor/details/Line.svelte";
  import Part from "../../editor/details/Part.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { LARGEST } from "../sheet";
  import { studio } from "../studio.svelte";
  import { keysOf, run } from "../commands";
  import { tip } from "../../lib/tip.svelte";

  const crop = $derived(studio.crop!);
  const RATIOS: [string, number | null][] = [["image.free", null], ["16:9", 16 / 9], ["4:3", 4 / 3], ["1:1", 1], ["4:5", 4 / 5], ["9:16", 9 / 16]];
  function shape(ratio: number | null) {
    studio.ratio = ratio;
    if (!ratio) return;
    const { x, y, width, height } = crop;
    const [w, h] = width / height > ratio ? [height * ratio, height] : [width, width / ratio];
    studio.crop = { x: Math.round(x + (width - w) / 2), y: Math.round(y + (height - h) / 2), width: Math.round(w), height: Math.round(h) };
  }
</script>

<Part id="image.crop" title={t("image.tool.crop")}>
  <div class="ratios" role="radiogroup" aria-label={t("image.ratio")}>
    {#each RATIOS as [name, ratio] (name)}
      <button role="radio" aria-checked={studio.ratio === ratio} onclick={() => shape(ratio)}><i style:aspect-ratio={ratio ?? 1.3} class={{ free: !ratio, tall: (ratio ?? 1.3) < 1 }}></i><span class="num">{ratio ? name : t("image.free")}</span></button>
    {/each}
  </div>
  <Line label={t("image.size")}>
    <span class="row pair"><Num value={crop.width} min={1} max={LARGEST} label={t("image.wide")} width={72} onchange={(width) => (studio.crop = { ...crop, width, height: studio.ratio ? Math.round(width / studio.ratio) : crop.height })} />×<Num value={crop.height} min={1} max={LARGEST} label={t("image.high")} width={72} onchange={(height) => (studio.crop = { ...crop, height, width: studio.ratio ? Math.round(height * studio.ratio) : crop.width })} /></span>
  </Line>
  <div class="turns">
    {#each ["turnLeft", "turnRight", "flipX", "flipY"] as const as id (id)}<button class="btn icon" aria-label={t(`image.${id}`)} {@attach tip(t(`image.${id}`), keysOf(id))} onclick={() => (run(id), studio.use("crop"))}><Icon name={id} size={17} /></button>{/each}
  </div>
  <div class="ends">
    <button class="btn" onclick={() => studio.use("select")}>{t("action.cancel")}</button>
    <button class="btn main" {@attach tip(t("image.applyCrop"), "Enter")} onclick={() => studio.applyCrop()}><Icon name="check" size={17} />{t("image.applyCrop")}</button>
  </div>
  <p class="faint minor">{t("image.cropAbout")}</p>
</Part>

<style>
  .ratios {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
    padding: 4px 0 10px;
  }
  .ratios button {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 7px;
    height: 62px;
    border-radius: var(--r1);
    background: var(--card);
    font-size: 12.5px;
    font-weight: 560;
  }
  .ratios button:hover {
    background: var(--raised);
  }
  .ratios [aria-checked="true"] {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1.5px var(--accent-line);
  }
  i {
    width: 26px;
    border: 1.6px solid currentColor;
    border-radius: 2px;
    max-height: 22px;
  }
  .tall {
    width: auto;
    height: 22px;
  }
  .free {
    border-style: dashed;
  }
  .pair {
    gap: 6px;
    color: var(--dim);
  }
  .turns {
    display: flex;
    gap: 6px;
    padding: 8px 0;
  }
  .turns .btn {
    flex: 1;
  }
  .ends {
    display: grid;
    grid-template-columns: 1fr 1.6fr;
    gap: 6px;
    padding: 4px 0 8px;
  }
</style>
