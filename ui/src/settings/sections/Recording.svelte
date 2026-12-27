<script lang="ts">
  import Select from "../../components/Select.svelte";
  import Slider from "../../components/Slider.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Settings } from "../../lib/api";
  import { bytes, megabytes } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { app, saveRecord, saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import { differs, lengthOptions, sizeOf } from "../choices";
  import Options from "../Options.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const record = $derived(settings.record);
  const held = $derived(sizeOf(record, record.replaySeconds));
  const room = $derived(settings.memoryLimit * 1024 * 1024);
  const cost = $derived(
    held > room && settings.spillToDisk ? t("replay.costDisk", { memory: bytes(room), disk: bytes(held - room) }) : t("replay.cost", { size: bytes(Math.min(held, room)) }),
  );
  const different = (key: "replaySeconds" | "cursor") => app.games.filter((game) => differs(game.record, record, [key]));
</script>

<Card>
  <Row id="mode" stacked>
    <Options value={settings.mode} label={t("set.mode")} options={(["games", "always", "manual"] as const).map((value) => ({ value, title: t(`mode.${value}`), text: t(`mode.${value}Text`) }))} onchange={(mode) => saveSettings({ mode })} />
  </Row>
</Card>
<Card>
  <Row id="replaySeconds" note={cost} games={different("replaySeconds")}>
    <div style:width="180px"><Select value={record.replaySeconds} options={lengthOptions(record.replaySeconds)} label={t("set.replaySeconds")} onchange={(replaySeconds) => saveRecord({ replaySeconds })} /></div>
  </Row>
  <Row id="memoryLimit">
    <div style:width="200px"><Slider value={settings.memoryLimit} min={128} max={4096} step={64} reset={512} label={t("set.memoryLimit")} text={megabytes(settings.memoryLimit)} oninput={(memoryLimit) => saveSettings({ memoryLimit })} /></div>
    <span class="num" style:width="62px" style:text-align="end">{megabytes(settings.memoryLimit)}</span>
  </Row>
  <Row id="spillToDisk"><Toggle on={settings.spillToDisk} label={t("set.spillToDisk")} onchange={(spillToDisk) => saveSettings({ spillToDisk })} /></Row>
</Card>
<Card>
  <Row id="preferScreen"><Toggle on={settings.preferScreen} label={t("set.preferScreen")} onchange={(preferScreen) => saveSettings({ preferScreen })} /></Row>
  <Row id="cursor" games={different("cursor")}><Toggle on={record.cursor} label={t("set.cursor")} onchange={(cursor) => saveRecord({ cursor })} /></Row>
</Card>
