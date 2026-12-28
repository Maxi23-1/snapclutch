<script lang="ts">
  import Slider from "../../components/Slider.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Settings } from "../../lib/api";
  import { percent } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { app, saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
</script>

<Card>
  <Row id="sound"><Toggle on={settings.sound} label={t("set.sound")} onchange={(sound) => saveSettings({ sound })} /></Row>
  {#if settings.sound}
    <Row id="soundVolume">
      <div style:width="200px"><Slider value={settings.soundVolume} step={0.05} reset={0.6} label={t("set.soundVolume")} text={percent(settings.soundVolume)} oninput={(soundVolume) => saveSettings({ soundVolume })} /></div>
      <span class="num" style:width="42px" style:text-align="end">{percent(settings.soundVolume)}</span>
    </Row>
  {/if}
  {#if app.platform === "windows"}<Row id="notice"><Toggle on={settings.notice} label={t("set.notice")} onchange={(notice) => saveSettings({ notice })} /></Row>{/if}
</Card>
