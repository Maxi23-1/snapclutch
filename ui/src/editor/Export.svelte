<script lang="ts">
  // Makes the finished video: small enough to send, or a file with everything set by hand. It is made in
  // the background, so the sheet closes at once.
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import Num from "../components/Num.svelte";
  import Segments from "../components/Segments.svelte";
  import Select from "../components/Select.svelte";
  import Slider from "../components/Slider.svelte";
  import Ticks from "../components/Ticks.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { output } from "../lib/actions";
  import type { Codec, FitPlan, Output } from "../lib/api";
  import { pickSavePath } from "../lib/bridge";
  import { bytes, clock, codecName, megabytes } from "../lib/format";
  import { number, t, tn } from "../lib/i18n.svelte";
  import { app } from "../lib/state.svelte";
  import { presetName } from "../library/menus";
  import { editor } from "./editor.svelte";
  import { ui } from "./ui.svelte";

  const { canvas } = editor.project!;
  const marked = editor.range;
  editor.prepare();
  let ranged = $state(!!marked);
  const length = $derived(ranged && marked ? marked.to - marked.from : editor.length);

  let mode = $state<"send" | "file">("send");
  const presets = app.settings.export.presets;
  let own = $state(app.settings.export.targetMb);
  let mb = $state(app.settings.export.targetMb);
  let plans = $state.raw<Record<string, FitPlan | null>>({});
  const keyOf = (mb: number) => `${mb}/${ranged}`;
  const plan = $derived(plans[keyOf(mb)]);
  const MB = 1024 * 1024;

  $effect(() => {
    // A range that is not wanted has to be out of the way while asking.
    for (const size of new Set([...presets.map((preset) => preset.mb), own])) {
      const key = keyOf(size);
      if (key in plans) continue;
      editor.plan(size, ranged).then((plan) => (plans = { ...plans, [key]: plan }));
    }
  });

  const chosen = $derived(presets.find((preset) => preset.mb === mb));
  const word = (quality: number) => t(quality >= 80 ? "quality.excellent" : quality >= 62 ? "quality.good" : quality >= app.settings.export.floor ? "quality.fair" : "quality.poor");
  const needed = $derived(plan && !plan.fits ? Math.ceil(plan.minimumBytes / MB / (1 - app.settings.export.margin)) : 0);
  const larger = $derived(presets.filter((preset) => preset.mb >= needed && preset.mb > mb).sort((a, b) => a.mb - b.mb)[0] ?? null);

  // A file
  let quality = $state(80);
  let codec = $state<Codec>(app.settings.export.codec);
  let height = $state(0);
  let fps = $state(0);
  const side = Math.min(canvas.width, canvas.height);
  const HEIGHTS = [2160, 1440, 1080, 720, 480].filter((one) => one < side);
  const RATES = [60, 30, 24].filter((one) => one < canvas.fps);

  async function make(change: Partial<Output>) {
    ui.exporting = false;
    ui.job = (await editor.export(output(change), ranged)) ?? null;
  }
  const send = (size = mb, split = false) => make({ targetMb: size, copy: true, split });
  async function save() {
    const name = (editor.project?.name || t("discover.untitled")).replace(/[\\/:*?"<>|]/g, "-");
    const path = await pickSavePath(`${name}.mp4`, "mp4");
    if (path) make({ quality, codec, height, fps, path });
  }
</script>

{#snippet expected(size: number)}
  {const plan = $derived(plans[keyOf(size)])}
  {#if plan && !plan.fits}<small class="bad">{t("share.tooSmall")}</small>
  {:else if plan}<span class="gauge"><Ticks value={plan.quality / 100} tone="text" height={7} /></span><small class="dim num">{word(plan.quality)} · {t("share.plan", { height: plan.height, fps: number(plan.fps) })}</small>
  {:else}<small class="faint">…</small>{/if}
{/snippet}

<Modal title={t("editor.export")} width={610} onclose={() => (ui.exporting = false)}>
  <div class="row head">
    <Segments value={mode} label={t("editor.export")} options={[{ value: "send", label: t("editor.toSend") }, { value: "file", label: t("editor.asFile") }]} onchange={(value) => (mode = value)} />
    <span class="grow"></span>
    {#if marked}<label class="row marked"><span>{t("editor.onlyMarked")}</span><Toggle on={ranged} label={t("editor.onlyMarked")} onchange={(on) => (ranged = on)} /></label>{/if}
    <span class="num dim">{clock(length)}</span>
  </div>

  {#if mode === "send"}
    <div class="sizes" role="radiogroup" aria-label={t("share.title")}>
      {#each presets as preset (preset.name + preset.mb)}
        <button role="radio" aria-checked={mb === preset.mb} onclick={() => (mb = preset.mb)}>
          <strong class="cut">{presetName(preset.name)}</strong><span class="num size">{megabytes(preset.mb)}</span>
          <span class="plan">{@render expected(preset.mb)}</span>
        </button>
      {/each}
      <div class={["own", { on: !chosen }]}>
        <strong>{t("share.own")}</strong>
        <Num value={own} min={1} max={10_000} unit="MB" label={t("share.ownValue")} width={104} onchange={(value) => (own = mb = value)} />
        <span class="plan">{@render expected(own)}</span>
      </div>
    </div>
    {#if plan && !plan.fits}
      <div class="ways">
        <p class="dim">{t("fit.text", { length: clock(length), size: bytes(plan.minimumBytes) })}</p>
        <button onclick={() => send(mb, true)}><span class="tile"><Icon name="split" size={20} /></span><span class="grow"><strong>{tn("fit.split", plan.parts)}</strong><small class="dim">{t("fit.splitText", { length: clock(length / plan.parts), size: megabytes(mb) })}</small></span><span class="mirror"><Icon name="forward" size={16} /></span></button>
        <button onclick={() => (mb = larger?.mb ?? (own = needed))}><span class="tile"><Icon name="bigger" size={20} /></span><span class="grow"><strong>{t("fit.larger", { size: megabytes(larger?.mb ?? needed) })}</strong><small class="dim">{larger ? t("fit.largerText", { name: presetName(larger.name) }) : t("fit.neededText")}</small></span><span class="mirror"><Icon name="forward" size={16} /></span></button>
      </div>
    {/if}
  {:else}
    <dl>
      <div><dt>{t("editor.quality")}</dt><dd class="slide"><Slider value={quality} min={40} max={100} step={1} label={t("editor.quality")} text={word(quality)} reset={80} oninput={(value) => (quality = value)} /><span class="num">{word(quality)}</span></dd></div>
      <div><dt>{t("editor.pixels")}</dt><dd><Select value={height} label={t("editor.pixels")} options={[{ value: 0, label: t("editor.likeCanvas", { size: `${canvas.width} × ${canvas.height}` }) }, ...HEIGHTS.map((value) => ({ value, label: `${value}p` }))]} onchange={(value) => (height = value)} /></dd></div>
      <div><dt>{t("editor.frameRate")}</dt><dd><Select value={fps} label={t("editor.frameRate")} options={[{ value: 0, label: t("editor.likeCanvas", { size: number(canvas.fps, 2) }) }, ...RATES.map((value) => ({ value, label: String(value) }))]} onchange={(value) => (fps = value)} /></dd></div>
      <div><dt>{t("editor.codec")}</dt><dd><Select value={codec} label={t("editor.codec")} options={(["h264", "hevc", "av1"] as const).map((value) => ({ value, label: codecName(value), note: t(`editor.codec.${value}`) }))} onchange={(value) => (codec = value)} /></dd></div>
    </dl>
  {/if}

  {#snippet footer()}
    {#if mode === "send"}
      {#if plan?.fits !== false}<button class="btn main big" onclick={() => send()}><Icon name="copy" />{chosen ? t("editor.copyFor", { name: presetName(chosen.name) }) : t("editor.copyUpTo", { size: megabytes(mb) })}</button>{/if}
    {:else}
      <button class="btn" onclick={() => make({ quality, codec, height, fps })}><Icon name="library" />{t("editor.toLibrary")}</button>
      <button class="btn main" onclick={save}><Icon name="save" />{t("action.saveAs")}</button>
    {/if}
  {/snippet}
</Modal>

<style>
  .head {
    gap: 14px;
    margin-bottom: 16px;
  }
  .marked {
    font-size: 14px;
  }
  .sizes {
    display: grid;
    gap: 4px;
  }
  .sizes button,
  .own {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 104px 216px;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--r1);
    background: var(--card);
  }
  .sizes button:hover {
    background: var(--raised);
  }
  .sizes button[aria-checked="true"],
  .own.on {
    background: var(--raised);
    box-shadow: inset 0 0 0 2px var(--accent-line);
  }
  .size {
    text-align: end;
  }
  .plan {
    display: flex;
    align-items: center;
    gap: 10px;
    white-space: nowrap;
  }
  .gauge {
    flex: 1;
    max-width: 62px;
  }
  .ways {
    display: grid;
    gap: 6px;
    margin-top: 14px;
  }
  .ways p {
    margin-bottom: 4px;
  }
  .ways button {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 14px;
    border-radius: var(--r2);
    background: var(--raised);
    transition: background var(--quick);
  }
  .ways button:hover {
    background: var(--hover);
  }
  .ways .mirror {
    color: var(--dim);
  }
  .ways strong,
  .ways small {
    display: block;
  }
  dl > div {
    display: grid;
    grid-template-columns: 150px 1fr;
    align-items: center;
    min-height: 48px;
  }
  dt {
    color: var(--dim);
  }
  .slide {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .slide span {
    width: 84px;
    text-align: end;
  }
</style>
