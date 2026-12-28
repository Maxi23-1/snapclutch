<script lang="ts">
  // Single pictures: the whole screen at once, or a part of it that is chosen with the snipping tool.
  import Icon from "../../components/Icon.svelte";
  import Segments from "../../components/Segments.svelte";
  import Shortcut from "../../components/Shortcut.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Action, ScreenshotSettings, Settings } from "../../lib/api";
  import { snip, snipVideo } from "../../lib/actions";
  import { ACTIONS } from "../../lib/colours";
  import { t } from "../../lib/i18n.svelte";
  import { app, saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import Options from "../Options.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const shots = $derived(settings.screenshots);
  const set = (change: Partial<ScreenshotSettings>) => saveSettings({ screenshots: { ...shots, ...change } });

  const KEYS: Action[] = ["screenshot", "snip", "snipVideo"];
  function setKeys(action: Action, keys: string) {
    const at = settings.hotkeys.findIndex((one) => one.action === action);
    saveSettings({ hotkeys: at < 0 ? [...settings.hotkeys, { action, keys, gesture: "tap", seconds: null }] : settings.hotkeys.with(at, { ...settings.hotkeys[at], keys }) });
  }
  /** Only Windows can show the small preview. */
  const AFTER = (["nothing", "preview", "editor"] as const).filter((one) => one !== "preview" || app.platform === "windows");
  /** Otherwise it would be gone as soon as it was taken. */
  const isLost = $derived(!shots.copy && !shots.save && shots.after === "nothing");
</script>

<Card>
  <Row id="shotKeys" stacked>
    <div class="keys">
      {#each KEYS as action (action)}
        <div><span class="tile" style:--tint="var({ACTIONS[action].colour})"><Icon name={ACTIONS[action].icon} /></span><span class="grow"><strong>{t(`hotkey.${action}`)}</strong><small class="dim">{t(`hotkey.${action}Text`)}</small></span><Shortcut keys={settings.hotkeys.find((one) => one.action === action)?.keys ?? ""} label={t(`hotkey.${action}`)} onchange={(keys) => setKeys(action, keys)} /></div>
      {/each}
    </div>
  </Row>
</Card>
<Card>
  <Row id="shotAfter" stacked>
    <Options value={shots.after} label={t("set.shotAfter")} options={AFTER.map((value) => ({ value, title: t(`shot.${value}`), text: t(`shot.${value}Text`) }))} onchange={(after) => set({ after })} />
  </Row>
  <Row id="shotCopy"><Toggle on={shots.copy} label={t("set.shotCopy")} onchange={(copy) => set({ copy })} /></Row>
  <Row id="shotSave"><Toggle on={shots.save} label={t("set.shotSave")} onchange={(save) => set({ save })} /></Row>
  {#if isLost}<p class="lost"><Icon name="warning" size={16} />{t("shot.lost")}</p>{/if}
</Card>
<Card>
  <Row id="shotFormat"><Segments value={shots.format} label={t("set.shotFormat")} options={(["png", "jpg", "webp"] as const).map((value) => ({ value, label: value.toUpperCase() }))} onchange={(format) => set({ format })} /></Row>
  <Row id="shotCountdown"><Segments value={shots.countdown} label={t("set.shotCountdown")} options={[0, 3, 5, 10].map((value) => ({ value, label: value ? t("unit.s", { n: value }) : t("shot.now") }))} onchange={(countdown) => set({ countdown })} /></Row>
  <Row id="shotMagnifier"><Toggle on={shots.magnifier} label={t("set.shotMagnifier")} onchange={(magnifier) => set({ magnifier })} /></Row>
</Card>
<div class="try">
  <button class="btn" onclick={() => void snip()}><Icon name="snip" />{t("shot.try")}</button>
  <button class="btn" disabled={app.recording.stats?.recording != null} onclick={() => void snipVideo()}><Icon name="snipVideo" />{t("hotkey.snipVideo")}</button>
  <p class="dim minor">{t("shot.video")}</p>
</div>

<style>
  .try {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .try p {
    flex-basis: 100%;
    max-width: 64ch;
    text-wrap: pretty;
  }
  .keys {
    display: grid;
    gap: 12px;
  }
  .keys > div {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 14px;
  }
  .grow {
    flex-basis: 180px;
  }
  strong,
  small {
    display: block;
  }
  strong {
    font-weight: 600;
  }
  .lost {
    display: flex;
    gap: 9px;
    padding: 0 20px 16px;
    color: var(--bad);
  }
</style>
