<script lang="ts">
  // Saves the finished picture as a file. How large it will be is known before.
  import { untrack } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import Segments from "../components/Segments.svelte";
  import Slider from "../components/Slider.svelte";
  import { call, pickSavePath } from "../lib/bridge";
  import { bytes, megabytes } from "../lib/format";
  import { number, t } from "../lib/i18n.svelte";
  import { app, attempt, toast } from "../lib/state.svelte";
  import { dataUrl, flatten, scaled, squeeze, weigh, type Format } from "./output";
  import { studio } from "./studio.svelte";

  const whole = flatten(studio.sheet!, studio.compositor);
  let format = $state<Format>("png");
  let quality = $state(90);
  let scale = $state(1);
  let size = $state<number | null>(null);
  let measuring = $state(false);
  let saving = $state(false);
  let hard = $state(false);
  const limit = app.settings.export.targetMb;

  let turn = 0;
  $effect(() => {
    const [how, good, by] = [format, quality, scale];
    const mine = ++turn;
    untrack(() => (measuring = true));
    const timer = setTimeout(async () => {
      const found = await weigh(scaled(whole, by, how), how, good);
      if (mine !== turn) return;
      size = found;
      measuring = false;
    }, 120);
    return () => clearTimeout(timer);
  });

  async function fit() {
    measuring = true;
    if (format === "png" && (await weigh(whole, "png", 100))! > limit * 1024 * 1024) format = "jpg";
    const found = await squeeze(whole, format, limit * 1024 * 1024);
    hard = !found;
    if (found) ({ quality, scale } = found);
    measuring = false;
  }
  async function save() {
    const name = (studio.title || t("image.untitled")).replace(/[\\/:*?"<>|]/g, "-");
    const path = await pickSavePath(`${name}.${format}`, format);
    if (!path) return;
    saving = true;
    const done = await attempt(dataUrl(scaled(whole, scale, format)).then((png) => call("image_export", { png, path, quality })).then(() => true));
    saving = false;
    if (!done) return;
    studio.exporting = false;
    toast(t("image.exported"), { tone: "good" });
  }
</script>

<Modal title={t("image.export")} width={460} onclose={() => (studio.exporting = false)}>
  <dl>
    <div><dt>{t("image.format")}</dt><dd><Segments value={format} label={t("image.format")} options={(["png", "jpg", "webp"] as const).map((value) => ({ value, label: value.toUpperCase() }))} onchange={(value) => (format = value)} /></dd></div>
    <p class="faint minor">{t(`image.format.${format}`)}</p>
    {#if format !== "png"}<div><dt>{t("editor.quality")}</dt><dd class="slide"><Slider value={quality} min={30} max={100} step={1} reset={90} label={t("editor.quality")} text={number(quality)} oninput={(value) => (quality = value)} /><span class="num">{number(quality)}</span></dd></div>{/if}
    <div><dt>{t("image.size")}</dt><dd class="slide"><Slider value={scale} min={0.1} max={1} step={0.05} label={t("image.size")} text="{number(scale * 100)}%" oninput={(value) => (scale = value)} /><span class="num">{number(scale * 100)}%</span></dd></div>
    <div class="sum num"><dt>{Math.round(whole.width * scale)} × {Math.round(whole.height * scale)}</dt><dd class={{ dim: measuring }}>{size === null ? "…" : t("image.about", { size: bytes(size) })}</dd></div>
  </dl>
  {#if hard}<p class="bad minor">{t("image.cannotFit")}</p>{/if}
  {#snippet footer()}
    <button class="btn" disabled={measuring} onclick={fit}><Icon name="smaller" size={17} />{t("image.fitInto", { size: megabytes(limit) })}</button>
    <button class="btn main" disabled={saving} onclick={save}><Icon name="save" size={17} />{t("action.saveAs")}</button>
  {/snippet}
</Modal>

<style>
  dl {
    display: grid;
    gap: 12px;
  }
  dl div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 34px;
  }
  dt {
    color: var(--dim);
  }
  p {
    margin-top: -6px;
  }
  .slide {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 260px;
  }
  .slide .num {
    width: 44px;
    text-align: end;
  }
  .sum {
    padding-top: 10px;
    border-top: 1px solid var(--line);
    font-weight: 600;
  }
</style>
