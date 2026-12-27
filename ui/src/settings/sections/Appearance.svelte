<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import Segments from "../../components/Segments.svelte";
  import Slider from "../../components/Slider.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import type { Settings } from "../../lib/api";
  import { percent } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { ACCENTS, inkOn } from "../../lib/look";
  import { saveSettings } from "../../lib/state.svelte";
  import Card from "../Card.svelte";
  import Options from "../Options.svelte";
  import Row from "../Row.svelte";

  let { settings }: { settings: Settings } = $props();
  const THEMES = ["dark", "light", "system"] as const;
  const accent = $derived(settings.accent.toLowerCase());
  const own = $derived(!ACCENTS.includes(accent));
  /** Everything grows under the pointer while this is dragged, so it only takes effect when let go. */
  let scale = $derived(settings.scale);
</script>

{#snippet picture(theme: (typeof THEMES)[number])}
  <svg viewBox="0 0 120 66" aria-hidden="true" class={theme}>
    {#each theme === "system" ? ["dark", "light"] : [theme] as half, at (half)}
      <g class={half} clip-path={at ? "inset(0 0 0 50%)" : undefined}>
        <rect class="chrome" width="120" height="66" />
        <path class="stage" d="M30 12h90v54H30z" />
        <rect class="line" x="6" y="18" width="17" height="3" /><rect class="line" x="6" y="26" width="13" height="3" /><rect class="line" x="6" y="34" width="16" height="3" />
        {#each [0, 1, 2, 3, 4, 5] as card (card)}<rect class="card" x={36 + (card % 3) * 28} y={19 + Math.floor(card / 3) * 23} width="24" height="16" rx="2" />{/each}
        <rect x="36" y="33" width="14" height="2" fill="var(--accent)" />
      </g>
    {/each}
  </svg>
{/snippet}

<Card>
  <Row id="theme" stacked><Options value={settings.theme} label={t("set.theme")} options={THEMES.map((value) => ({ value, title: t(`theme.${value}`) }))} {picture} onchange={(theme) => saveSettings({ theme })} /></Row>
  <Row id="accent" stacked>
    <div class="colours" role="radiogroup" aria-label={t("set.accent")}>
      {#each ACCENTS as colour (colour)}
        <button role="radio" aria-checked={colour === accent} aria-label={t("accent.colour", { code: colour })} style:background={colour} style:color={inkOn(colour)} onclick={() => saveSettings({ accent: colour })}>{#if colour === accent}<Icon name="check" size={16} />{/if}</button>
      {/each}
      <label class={["own", { on: own }]} style:background={own ? accent : undefined} style:color={own ? inkOn(accent) : undefined}><Icon name={own ? "check" : "pencil"} size={16} /><input type="color" value={accent} aria-label={t("accent.own")} oninput={(event) => saveSettings({ accent: event.currentTarget.value })} /></label>
    </div>
  </Row>
</Card>
<Card>
  <Row id="scale">
    <div style:width="180px"><Slider value={scale} min={0.85} max={1.25} step={0.05} reset={1} label={t("set.scale")} text={percent(scale)} oninput={(next) => (scale = next)} onchange={(next) => saveSettings({ scale: Math.round(next * 100) / 100 })} /></div>
    <span class="num" style:width="42px" style:text-align="end">{percent(scale)}</span>
  </Row>
  <Row id="roundness"><div style:width="230px"><Slider value={settings.roundness} step={0.05} reset={0.6} label={t("set.roundness")} text={percent(settings.roundness)} oninput={(roundness) => saveSettings({ roundness })} /></div></Row>
  <Row id="compact"><Segments value={settings.compact} label={t("set.compact")} options={[{ value: false, label: t("compact.off") }, { value: true, label: t("compact.on") }]} onchange={(compact) => saveSettings({ compact })} /></Row>
  <Row id="animations"><Toggle on={settings.animations} label={t("set.animations")} onchange={(animations) => saveSettings({ animations })} /></Row>
</Card>

<style>
  svg {
    display: block;
    width: 100%;
    margin-bottom: 8px;
    border-radius: calc(var(--round) * 8px);
    box-shadow: 0 0 0 1px var(--line);
  }
  .dark {
    --a: #17181a;
    --b: #060607;
    --c: #2b2d31;
  }
  .light {
    --a: #dfe2e4;
    --b: #ffffff;
    --c: #c9ced1;
  }
  .chrome {
    fill: var(--a);
  }
  .stage {
    fill: var(--b);
  }
  .card,
  .line {
    fill: var(--c);
  }
  .colours {
    display: flex;
    flex-wrap: wrap;
    gap: 9px;
  }
  .colours > * {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: var(--r1);
  }
  .colours > :global([aria-checked="true"]),
  .on {
    box-shadow: 0 0 0 2px var(--card), 0 0 0 4px var(--text);
  }
  .own {
    position: relative;
    background: var(--raised);
    color: var(--dim);
  }
  .own:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: 2px;
  }
  .own input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
  }
</style>
