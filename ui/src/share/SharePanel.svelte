<script lang="ts">
  // How the clip would look in each size, before anything is made.
  import Icon from "../components/Icon.svelte";
  import Num from "../components/Num.svelte";
  import Popover from "../components/Popover.svelte";
  import Ticks from "../components/Ticks.svelte";
  import { copyFiles, copyToFit } from "../lib/actions";
  import type { FitPlan } from "../lib/api";
  import { call } from "../lib/bridge";
  import { bytes, megabytes } from "../lib/format";
  import { number, t } from "../lib/i18n.svelte";
  import { nav } from "../lib/nav.svelte";
  import type { Cut } from "../lib/sheets.svelte";
  import { app, saveSettings } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import { presetName } from "../library/menus";

  let { anchor, cut, shorten, onclose }: { anchor: HTMLElement; cut: Cut; shorten: (seconds: number) => void; onclose: () => void } = $props();

  const presets = $derived(app.settings.export.presets);
  const target = $derived(app.settings.export.targetMb);
  let own = $state(app.settings.export.targetMb);
  let plans = $state.raw<Record<number, FitPlan>>({});

  $effect(() => {
    const { clip, from, to } = cut;
    for (const mb of new Set([...presets.map((preset) => preset.mb), own])) {
      call("plan_fit", { id: clip.id, from, to, targetMb: mb }).then((plan) => (plans = { ...plans, [mb]: plan })).catch(() => {});
    }
  });

  const untouched = $derived(!cut.volumes && cut.from === 0 && cut.to === cut.clip.duration);
  const word = (quality: number) => t(quality >= 80 ? "quality.excellent" : quality >= 62 ? "quality.good" : quality >= app.settings.export.floor ? "quality.fair" : "quality.poor");

  function choose(mb: number) {
    onclose();
    copyToFit(cut, mb, shorten);
  }
</script>

{#snippet expected(mb: number)}
  {const plan = $derived(plans[mb])}
  {#if untouched && cut.clip.bytes <= mb * 1024 * 1024}<small class="dim">{t("share.fitsAlready")}</small>
  {:else if plan && !plan.fits}<small class="bad">{t("share.tooSmall")}</small>
  {:else if plan}<span class="plan"><span class="gauge"><Ticks value={plan.quality / 100} tone={plan.quality >= 62 ? "good" : "accent"} height={7} /></span><small class="dim num">{word(plan.quality)} · {t("share.plan", { height: plan.height, fps: number(plan.fps) })}</small></span>
  {:else}<small class="faint">…</small>{/if}
{/snippet}

<Popover {anchor} label={t("share.title")} end width={360} {onclose}>
  <div class="row top"><h3 class="grow">{t("share.title")}</h3><button class="link" onclick={() => (onclose(), nav.go({ page: "settings", section: "sharing", setting: "presets" }))}>{t("share.edit")}</button></div>
  <ul>
    {#each presets as preset (preset.name + preset.mb)}
      <li>
        <button class="size" onclick={() => choose(preset.mb)}>
          <span class="line"><strong class="grow cut">{presetName(preset.name)}</strong><span class="num">{megabytes(preset.mb)}</span></span>
          {@render expected(preset.mb)}
        </button>
        <button class={["pin", { on: preset.mb === target }]} aria-pressed={preset.mb === target} aria-label={preset.mb === target ? t("share.default") : t("share.makeDefault")} {@attach tip(preset.mb === target ? t("share.default") : t("share.makeDefault"))} onclick={() => saveSettings({ export: { ...app.settings.export, targetMb: preset.mb } })}><Icon name={preset.mb === target ? "starFull" : "star"} size={16} /></button>
      </li>
    {/each}
  </ul>
  <div class="own">
    <div class="grow"><span>{t("share.own")}</span>{@render expected(own)}</div>
    <Num value={own} min={1} max={10_000} unit="MB" label={t("share.ownValue")} width={92} onchange={(mb) => (own = mb)} />
    <button class="btn" onclick={() => choose(own)}><Icon name="copy" />{t("action.copy")}</button>
  </div>
  <button class="size original" onclick={() => (onclose(), copyFiles([cut.clip.id]))}>
    <span class="line"><strong class="grow">{t("share.original")}</strong></span><small class="dim num">{t("share.originalText", { size: bytes(cut.clip.bytes) })}</small>
  </button>
</Popover>

<style>
  .top {
    margin-bottom: 8px;
  }
  .link {
    color: var(--dim);
    font-size: 13px;
    text-decoration: underline;
    text-underline-offset: 3px;
    text-decoration-color: var(--edge);
  }
  .link:hover {
    color: var(--text);
  }
  ul {
    margin: 0 -8px;
  }
  li {
    position: relative;
  }
  .size {
    display: grid;
    gap: 3px;
    width: 100%;
    padding: 8px 40px 8px 8px;
    border-radius: var(--r1);
    transition: background var(--quick);
  }
  :global([dir="rtl"]) .size {
    padding: 8px 8px 8px 40px;
  }
  .size:hover {
    background: var(--raised);
  }
  .line {
    display: flex;
    gap: 10px;
  }
  .plan {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .gauge {
    flex: none;
    width: 78px;
  }
  small {
    font-size: 12.5px;
  }
  .pin {
    position: absolute;
    inset-inline-end: 4px;
    top: 50%;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    margin-top: -16px;
    border-radius: var(--r1);
    color: var(--faint);
  }
  .pin:hover {
    background: var(--hover);
    color: var(--text);
  }
  .pin.on {
    color: var(--star);
  }
  .own {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 6px 0;
    padding: 12px 0;
    border-block: 1px solid var(--line);
  }
  .own .grow {
    display: grid;
    gap: 3px;
    font-weight: 600;
  }
  .own .gauge {
    display: none;
  }
  .own small {
    font-weight: 400;
  }
  .original {
    width: calc(100% + 16px);
    margin: 0 -8px -6px;
  }
</style>
