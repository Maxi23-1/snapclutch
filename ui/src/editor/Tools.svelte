<script lang="ts">
  // The row over the timeline: what is done most, what is marked, and how the timeline behaves.
  import Icon from "../components/Icon.svelte";
  import Slider from "../components/Slider.svelte";
  import { t } from "../lib/i18n.svelte";
  import { tip } from "../lib/tip.svelte";
  import { canRun, commandOf, keysOf, run, type CommandId } from "./commands";
  import { clockLabel } from "./draw";
  import { editor } from "./editor.svelte";
  import Tempo from "./Tempo.svelte";
  import { ui } from "./ui.svelte";

  const { view } = editor;
  let anchor = $state<HTMLElement | null>(null);
  const FAR = 6000;
  // Every step of the slider zooms by the same factor.
  const zoom = $derived(Math.log(view.scale / view.least) / Math.log(FAR / view.least));
</script>

{#snippet tool(id: CommandId, on?: boolean, words = false)}
  {const { icon, label } = $derived(commandOf(id))}
  <button class={["btn bare", words ? "words" : "icon", { on }]} data-tour={id} aria-label={t(label)} aria-pressed={on} disabled={!canRun(id)} {@attach tip(t(label), keysOf(id))} onclick={(event) => (event.currentTarget.blur(), run(id))}>
    <Icon name={icon!} size={17} />{#if words}<span>{t(label)}</span>{/if}
  </button>
{/snippet}

<div class="tools">
  <div class="group">{@render tool("undo")}{@render tool("redo")}</div>
  <div class="group">
    {@render tool("split", undefined, true)}
    {@render tool("trimStart")}{@render tool("trimEnd")}{@render tool("delete")}
  </div>
  <div class="group extra">{@render tool("text")}{@render tool("marker")}</div>
  {#if editor.range}
    <div class="range">
      <span class="num">{t("player.selected", { length: clockLabel(editor.range.to - editor.range.from, 0.1) })}</span>
      <button class="btn bare" {@attach tip(t("editor.keepRange"), keysOf("keep"))} onclick={() => run("keep")}>{t("editor.keepOnly")}</button>
      <button class="btn icon bare" aria-label={t("editor.clearRange")} {@attach tip(t("editor.clearRange"), "Escape")} onclick={() => editor.setRange(null)}><Icon name="close" size={15} /></button>
    </div>
  {:else if editor.busy}
    <span class="busy dim cut"><i><Icon name="reset" size={14} /></i>{t(editor.busy)}</span>
  {/if}
  <span class="hint faint grow cut">{editor.pointed && !editor.busy && !editor.range ? t(`editor.hint.${editor.pointed}`) : ""}</span>
  <div class="group">
    {@render tool("magnet", editor.magnet)}{@render tool("snapping", editor.snapping)}{@render tool("lines", editor.lines)}
    <button bind:this={anchor} class={["btn bare icon", { on: editor.tempo && editor.grid }]} aria-label={t("editor.tempo")} aria-expanded={ui.tempo} {@attach tip(t("editor.tempo"))} onclick={() => (ui.tempo = !ui.tempo)}><Icon name="metronome" size={17} /></button>
  </div>
  <div class="group">
    {@render tool("zoomOut")}
    <span class="zoom"><Slider value={zoom} label={t("editor.zoom")} step={0.001} oninput={(value) => view.zoom((view.least * (FAR / view.least) ** value) / view.scale, (editor.now - view.from) * view.scale, false)} /></span>
    {@render tool("zoomIn")}{@render tool("fit")}
  </div>
</div>
{#if ui.tempo && anchor}<Tempo {anchor} onclose={() => (ui.tempo = false)} />{/if}

<style>
  .tools {
    flex: none;
    display: flex;
    align-items: center;
    gap: 14px;
    height: 46px;
    padding: 0 10px;
    container: tools / inline-size;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 1px;
  }
  .words {
    padding: 0 11px 0 9px;
    gap: 7px;
  }
  .on {
    color: var(--text);
    background: var(--raised);
  }
  .on:hover {
    background: var(--hover);
  }
  .range {
    display: flex;
    align-items: center;
    height: var(--control);
    padding-inline-start: 12px;
    border-radius: var(--r1);
    background: var(--card);
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
  }
  .busy {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
  }
  .busy i {
    display: grid;
    animation: spin 1.2s linear infinite;
  }
  .hint {
    font-size: 13px;
  }
  .zoom {
    width: 96px;
  }
  @container tools (max-width: 860px) {
    .zoom {
      display: none;
    }
  }
</style>
