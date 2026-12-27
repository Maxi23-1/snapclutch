<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Num from "../../components/Num.svelte";
  import Select from "../../components/Select.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Hardware, Quality, RecordSettings, Settings } from "../../lib/api";
  import { call } from "../../lib/bridge";
  import { bytes, codecName, encoderName, pictureName, span } from "../../lib/format";
  import { maybe, t } from "../../lib/i18n.svelte";
  import { app, attempt, saveRecord } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import { codecOptions, differs, encoderOptions, fpsOptions, heightOptions, PARTS, sizeOf } from "../choices";
  import Options from "../Options.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const record = $derived(settings.record);
  let found = $state.raw<{ record: RecordSettings; reasons: string[] } | null>(null);
  let hardware = $state.raw<Hardware | null>(null);

  const QUALITIES: Exclude<Quality, "custom">[] = ["light", "balanced", "high", "ultra"];
  const quality = $derived(record.quality === "custom" ? "balanced" : record.quality);
  const games = $derived(app.games.filter((game) => differs(game.record, record, PARTS.quality)));

  $effect(() => {
    const wanted = quality;
    call("recommend", { quality: wanted }).then((answer) => wanted === quality && (found = answer)).catch(() => {});
  });
  call("hardware", { test: false }).then((answer) => (hardware = answer)).catch(() => {});

  async function choose(quality: Quality) {
    const answer = await attempt(call("recommend", { quality }));
    if (!answer) return;
    const { height, fps, bitrate, codec, encoder } = answer.record;
    saveRecord({ automatic: true, quality, height, fps, bitrate, codec, encoder });
  }
  /** By hand starts with what was chosen, so nothing jumps. */
  const setAutomatic = (on: boolean) => (on ? choose(quality) : saveRecord({ automatic: false, quality: "custom" }));

  const shown = $derived(record.automatic ? (found?.record ?? record) : record);
</script>

<Card>
  <Row id="automatic" {games}><Toggle on={record.automatic} label={t("set.automatic")} onchange={setAutomatic} /></Row>
  {#if record.automatic}
    <Row id="quality" stacked>
      <Options value={quality} label={t("set.quality")} options={QUALITIES.map((value) => ({ value, title: t(`picture.${value}`), text: t(`picture.${value}Text`) }))} onchange={choose} />
      {#snippet below()}
        <div class="chosen">
          <div class="facts num">
            <strong>{pictureName(shown.height, shown.fps)}</strong>
            <span>{codecName(shown.codec)}</span>
            {#if shown.encoder}<span>{encoderName(shown.encoder)}</span>{/if}
            <span>{t("unit.mbit", { n: Math.round(shown.bitrate / 1000) })}</span>
            <span class="dim">{t("quality.clipSize", { length: span(30), size: bytes(sizeOf(shown, 30)) })}</span>
          </div>
          {#if found}
            <ul>
              {#each found.reasons as reason (reason)}<li class="dim minor"><Icon name="check" size={14} />{maybe(`reason.${reason}`, reason)}</li>{/each}
            </ul>
          {/if}
        </div>
      {/snippet}
    </Row>
  {:else}
    <Row id="height"><div style:width="150px"><Select value={record.height} options={heightOptions()} label={t("set.height")} onchange={(height) => saveRecord({ height })} /></div></Row>
    <Row id="fps"><div style:width="150px"><Select value={record.fps} options={fpsOptions()} label={t("set.fps")} onchange={(fps) => saveRecord({ fps })} /></div></Row>
    <Row id="bitrate" note={t("quality.clipSize", { length: span(30), size: bytes(sizeOf(record, 30)) }) + "."}><Num value={record.bitrate / 1000} min={1} max={200} unit="Mbit/s" label={t("set.bitrate")} width={150} onchange={(mbit) => saveRecord({ bitrate: mbit * 1000 })} /></Row>
    <Row id="codec"><div style:width="150px"><Select value={record.codec} options={codecOptions()} label={t("set.codec")} onchange={(codec) => saveRecord({ codec })} /></div></Row>
    <Row id="encoder"><div style:width="220px"><Select value={record.encoder} options={encoderOptions(hardware?.encoders.map((one) => one.kind) ?? [])} label={t("set.encoder")} onchange={(encoder) => saveRecord({ encoder })} /></div></Row>
  {/if}
</Card>

<style>
  .chosen {
    display: grid;
    gap: 11px;
    padding: 14px 15px;
    border-radius: var(--r1);
    background: var(--stage);
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 3px 14px;
  }
  .facts strong {
    color: var(--accent-text);
    font-size: 17px;
  }
  ul {
    display: grid;
    gap: 4px;
  }
  li {
    display: flex;
    align-items: baseline;
    gap: 9px;
  }
  li :global(svg) {
    color: var(--good);
    position: relative;
    top: 2px;
  }
</style>
