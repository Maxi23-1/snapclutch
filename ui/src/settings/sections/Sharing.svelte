<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Num from "../../components/Num.svelte";
  import Segments from "../../components/Segments.svelte";
  import Select from "../../components/Select.svelte";
  import Slider from "../../components/Slider.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Settings } from "../../lib/api";
  import { megabytes, percent } from "../../lib/format";
  import { number, t } from "../../lib/i18n.svelte";
  import { presetName } from "../../library/menus";
  import { saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import { codecOptions } from "../choices";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const sharing = $derived(settings.export);
  const change = (what: Partial<Settings["export"]>) => saveSettings({ export: { ...sharing, ...what } });
  const setPreset = (at: number, what: Partial<{ name: string; mb: number }>) => {
    const before = sharing.presets[at];
    const presets = sharing.presets.with(at, { ...before, ...what });
    // The Copy button follows the size it was set to.
    change({ presets, ...(what.mb && before.mb === sharing.targetMb ? { targetMb: what.mb } : {}) });
  };
  const known = $derived([
    ...sharing.presets.map((preset, at) => ({ value: at, label: presetName(preset.name), note: megabytes(preset.mb) })),
    ...(sharing.presets.some((preset) => preset.mb === sharing.targetMb) ? [] : [{ value: -1, label: megabytes(sharing.targetMb) }]),
  ]);
</script>

<Card>
  <Row id="targetMb">
    <div style:width="220px"><Select value={sharing.presets.findIndex((preset) => preset.mb === sharing.targetMb)} options={known} label={t("set.targetMb")} onchange={(at) => at >= 0 && change({ targetMb: sharing.presets[at].mb })} /></div>
    <Num value={sharing.targetMb} min={1} max={10_000} unit="MB" label={t("set.targetMb")} width={100} onchange={(targetMb) => change({ targetMb })} />
  </Row>
  <Row id="presets" stacked>
    <ul>
      {#each sharing.presets as preset, at (at)}
        <li>
          <input class="field" value={presetName(preset.name)} aria-label={t("preset.name")} maxlength="60" onchange={(event) => event.currentTarget.value.trim() !== presetName(preset.name) && setPreset(at, { name: event.currentTarget.value.trim() || preset.name })} />
          <Num value={preset.mb} min={1} max={10_000} unit="MB" label={t("preset.size")} width={112} onchange={(mb) => setPreset(at, { mb })} />
          <button class="btn icon bare" aria-label={t("preset.remove", { name: presetName(preset.name) })} onclick={() => change({ presets: sharing.presets.filter((_, index) => index !== at) })}><Icon name="close" size={15} /></button>
        </li>
      {/each}
    </ul>
    {#snippet below()}<div><button class="btn" onclick={() => change({ presets: [...sharing.presets, { name: t("preset.new"), mb: 8 }] })}><Icon name="plus" size={16} />{t("preset.add")}</button></div>{/snippet}
  </Row>
</Card>
<Card>
  <Row id="effort"><Segments value={sharing.effort} label={t("set.effort")} options={(["fast", "balanced", "best"] as const).map((value) => ({ value, label: t(`effort.${value}`) }))} onchange={(effort) => change({ effort })} /></Row>
  <Row id="floor">
    <div style:width="180px"><Slider value={sharing.floor} min={20} max={85} step={1} reset={45} label={t("set.floor")} oninput={(floor) => change({ floor })} /></div>
    <span class="num" style:width="30px" style:text-align="end">{number(sharing.floor)}</span>
  </Row>
  <Row id="margin">
    <div style:width="180px"><Slider value={sharing.margin} min={0} max={0.15} step={0.01} reset={0.03} label={t("set.margin")} text={percent(sharing.margin)} oninput={(margin) => change({ margin })} /></div>
    <span class="num" style:width="30px" style:text-align="end">{percent(sharing.margin)}</span>
  </Row>
  <Row id="exportCodec"><div style:width="150px"><Select value={sharing.codec} options={codecOptions()} label={t("set.exportCodec")} onchange={(codec) => change({ codec })} /></div></Row>
  <Row id="copyWhenDone"><Toggle on={sharing.copyWhenDone} label={t("set.copyWhenDone")} onchange={(copyWhenDone) => change({ copyWhenDone })} /></Row>
</Card>

<style>
  ul {
    display: grid;
    gap: 6px;
  }
  li {
    display: flex;
    gap: 6px;
  }
</style>
