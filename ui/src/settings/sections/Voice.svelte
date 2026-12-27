<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import Slider from "../../components/Slider.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Settings } from "../../lib/api";
  import { percent } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { app, saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import { clipLengths } from "../choices";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const voice = $derived(settings.voice);
  const change = (what: Partial<Settings["voice"]>) => saveSettings({ voice: { ...voice, ...what } });
  const missing = $derived(app.missing.includes("voice"));
</script>

<Card>
  <Row id="voice"><Toggle on={voice.enabled} disabled={missing} label={t("set.voice")} onchange={(enabled) => change({ enabled })} /></Row>
  {#if missing}<p class="missing dim"><Icon name="info" />{t("voice.missing")}</p>{/if}
</Card>
{#if voice.enabled}
  <Card>
    <Row id="phrases" stacked>
      <ul>
        {#each voice.phrases as phrase, at (at)}
          <li>
            <input class="field" value={phrase.text} aria-label={t("voice.phrase")} placeholder={t("voice.phrase")} maxlength="60" onchange={(event) => change({ phrases: voice.phrases.with(at, { ...phrase, text: event.currentTarget.value.trim() }) })} />
            <div class="length"><Select value={phrase.seconds} options={clipLengths(phrase.seconds)} label={t("hotkey.length")} onchange={(seconds) => change({ phrases: voice.phrases.with(at, { ...phrase, seconds }) })} /></div>
            <button class="btn icon bare" aria-label="{t('action.remove')}: {phrase.text}" onclick={() => change({ phrases: voice.phrases.filter((_, index) => index !== at) })}><Icon name="close" size={15} /></button>
          </li>
        {/each}
      </ul>
      {#snippet below()}<div><button class="btn" onclick={() => change({ phrases: [...voice.phrases, { text: "", seconds: 30 }] })}><Icon name="plus" size={16} />{t("voice.add")}</button></div>{/snippet}
    </Row>
    <Row id="confidence">
      <div style:width="200px"><Slider value={voice.confidence} min={0.2} max={0.95} step={0.05} reset={0.5} label={t("set.confidence")} text={percent(voice.confidence)} oninput={(confidence) => change({ confidence })} /></div>
      <span class="num" style:width="42px" style:text-align="end">{percent(voice.confidence)}</span>
    </Row>
  </Card>
{/if}

<style>
  ul {
    display: grid;
    gap: 6px;
  }
  li {
    display: flex;
    gap: 6px;
  }
  .length {
    flex: none;
    width: 140px;
  }
  .missing {
    display: flex;
    gap: 10px;
    padding: 0 20px 16px;
  }
</style>
