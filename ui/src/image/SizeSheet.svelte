<script lang="ts">
  // Another size for the whole picture, or only for the canvas that it lies on.
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import Num from "../components/Num.svelte";
  import Segments from "../components/Segments.svelte";
  import { number, t } from "../lib/i18n.svelte";
  import { tip } from "../lib/tip.svelte";
  import Swatches from "./look/Swatches.svelte";
  import { LARGEST, type Point } from "./sheet";
  import { studio } from "./studio.svelte";

  const sheet = studio.sheet!;
  let width = $state(sheet.width);
  let height = $state(sheet.height);
  let linked = $state(true);
  let anchor = $state.raw<Point>([0.5, 0.5]);
  let background = $state(sheet.background);
  const whole = $derived(studio.sizing === "picture");
  const PERCENT = [25, 50, 75, 150, 200];
  const fits = (value: number) => Math.min(LARGEST, Math.max(1, Math.round(value)));
  function setWidth(value: number) {
    width = fits(value);
    if (linked && whole) height = fits((width * sheet.height) / sheet.width);
  }
  function setHeight(value: number) {
    height = fits(value);
    if (linked && whole) width = fits((height * sheet.width) / sheet.height);
  }
  function apply() {
    if (whole) studio.resize(width, height);
    else studio.extend(width, height, anchor, background);
    studio.sizing = null;
  }
  const PLACES = [0, 0.5, 1];
</script>

<Modal title={t(whole ? "image.resize" : "image.canvas")} width={430} onclose={() => (studio.sizing = null)}>
  <form id="size" onsubmit={(event) => (event.preventDefault(), apply())}>
    <Segments value={studio.sizing!} label={t("image.size")} options={[{ value: "picture", label: t("image.resize") }, { value: "canvas", label: t("image.canvas") }]} onchange={(value) => (studio.sizing = value)} />
    <p class="dim">{t(whole ? "image.resizeAbout" : "image.canvasAbout")}</p>
    <div class="row">
      <Num value={width} min={1} max={LARGEST} unit="px" label={t("image.wide")} width={124} onchange={setWidth} />
      {#if whole}<button type="button" class={["btn icon bare", { on: linked }]} aria-pressed={linked} aria-label={t("image.keepShape")} {@attach tip(t("image.keepShape"))} onclick={() => (linked = !linked)}><Icon name={linked ? "link" : "unlink"} size={17} /></button>{:else}<span class="dim">×</span>{/if}
      <Num value={height} min={1} max={LARGEST} unit="px" label={t("image.high")} width={124} onchange={setHeight} />
    </div>
    {#if whole}
      <div class="row">{#each PERCENT as percent (percent)}<button type="button" class="btn num" disabled={Math.max(sheet.width, sheet.height) * percent > LARGEST * 100} onclick={() => ((width = fits((sheet.width * percent) / 100)), (height = fits((sheet.height * percent) / 100)))}>{number(percent)}%</button>{/each}</div>
    {:else}
      <div class="row wide">
        <div class="anchor" role="radiogroup" aria-label={t("image.anchor")}>
          {#each PLACES as y (y)}{#each PLACES as x (x)}<button type="button" role="radio" aria-checked={anchor[0] === x && anchor[1] === y} aria-label="{t('image.anchor')} {x * 100}, {y * 100}" onclick={() => (anchor = [x, y])}></button>{/each}{/each}
        </div>
        <p class="faint minor grow">{t("image.anchorAbout")}</p>
      </div>
      <Swatches label={t("editor.background")} none value={background} onchange={(color) => (background = color)} />
    {/if}
  </form>
  {#snippet footer()}
    <button class="btn" onclick={() => (studio.sizing = null)}>{t("action.cancel")}</button>
    <button class="btn main" type="submit" form="size" disabled={width === sheet.width && height === sheet.height && background === sheet.background}>{t("action.change")}</button>
  {/snippet}
</Modal>

<style>
  form {
    display: grid;
    gap: 14px;
    justify-items: start;
  }
  form > :global(.colour) {
    width: 100%;
  }
  .on {
    color: var(--accent-text);
  }
  .row {
    flex-wrap: wrap;
    gap: 8px;
  }
  .wide {
    width: 100%;
    gap: 16px;
    flex-wrap: nowrap;
  }
  .anchor {
    display: grid;
    grid-template-columns: repeat(3, 24px);
    gap: 3px;
  }
  .anchor button {
    height: 24px;
    border-radius: 4px;
    background: var(--raised);
  }
  .anchor button:hover {
    background: var(--hover);
  }
  .anchor [aria-checked="true"] {
    background: var(--accent);
  }
</style>
