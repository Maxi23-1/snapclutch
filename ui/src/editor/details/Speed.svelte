<script lang="ts">
  // How fast a clip goes, and in which direction.
  import Icon from "../../components/Icon.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import { number, t } from "../../lib/i18n.svelte";
  import { keysOf, run } from "../commands";
  import type { AnyClip } from "../edit";
  import { editor } from "../editor.svelte";
  import { tip } from "../../lib/tip.svelte";
  import Amount from "./Amount.svelte";
  import Line from "./Line.svelte";
  import Part from "./Part.svelte";

  let { clip }: { clip: AnyClip } = $props();
  const USUAL = [0.25, 0.5, 1, 1.5, 2, 4];
  const isFrozen = $derived("freeze" in clip && clip.freeze);
</script>

{#if !isFrozen}
  <Part id="speed" title={t("editor.speed")}>
    <Amount label={t("editor.speed")} value={clip.speed} min={0.1} max={10} log unit="×" digits={2} reset={1} oninput={(speed, done) => editor.setSpeed(speed, done)} />
    <div class="usual">{#each USUAL as speed (speed)}<button class="num" aria-pressed={Math.abs(clip.speed - speed) < 0.005} onclick={() => editor.setSpeed(speed)}>{number(speed, 2)}×</button>{/each}</div>
    <Line label={t("editor.reverse")}><Toggle on={clip.reverse} label={t("editor.reverse")} onchange={() => editor.reverse()} /></Line>
    {#if "content" in clip}<button class="btn" {@attach tip(t("editor.freeze"), keysOf("freeze"))} onclick={() => run("freeze")}><Icon name="freeze" size={17} />{t("editor.freeze")}</button>{/if}
  </Part>
{/if}

<style>
  .usual {
    display: flex;
    gap: 3px;
    margin: 4px 0 6px;
  }
  .usual button {
    flex: 1;
    height: 28px;
    border-radius: 6px;
    background: var(--card);
    color: var(--dim);
    font-size: 13px;
    font-weight: 600;
    text-align: center;
  }
  .usual button:hover {
    background: var(--raised);
    color: var(--text);
  }
  .usual button[aria-pressed="true"] {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .btn {
    margin: 4px 0 6px;
  }
</style>
