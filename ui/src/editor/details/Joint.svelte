<script lang="ts">
  // The transition that is selected on the timeline.
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import type { Ease, PictureClip, Transition } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { catalog, choiceName, paramName, transitionName } from "../catalog.svelte";
  import { transitionOf } from "../effects";
  import { editor } from "../editor.svelte";
  import { EASES } from "../scene";
  import Amount from "./Amount.svelte";
  import Colour from "./Colour.svelte";
  import Line from "./Line.svelte";
  import Part from "./Part.svelte";

  let { clip, side }: { clip: PictureClip; side: "enter" | "leave" } = $props();
  const by = $derived(clip[side]);
  const spec = $derived(by && catalog.transition(by.kind));
  const set = (change: Partial<Transition>, done = true) => editor.setTransition(clip.id, side, { ...by!, ...change }, done);
  const hex = (value: number) => `#${Math.round(value).toString(16).padStart(6, "0")}`;

  function choose(kind: string) {
    const next = catalog.transition(kind);
    if (next) set({ ...transitionOf(next, by!.length), ease: by!.ease });
  }
</script>

{#if by && spec}
  <Part id="transition" title={t("editor.transition")}>
    {#snippet end()}<button class="btn icon bare" aria-label={t("action.remove")} {@attach tip(t("action.remove"))} onclick={() => (editor.setTransition(clip.id, side, null), (editor.joint = null))}><Icon name="trash" size={16} /></button>{/snippet}
    <Line label={t("editor.kind")}><Select value={by.kind} label={t("editor.kind")} options={(catalog.all?.transitions ?? []).map((one) => ({ value: one.kind, label: transitionName(one) }))} onchange={choose} /></Line>
    <Amount label={t("editor.length")} value={by.length} min={0.1} max={Math.max(0.2, Math.min(5, clip.length))} step={0.05} unit="s" reset={0.6} oninput={(length, done) => set({ length }, done)} />
    <Line label={t("editor.ease")}><Select value={by.ease} label={t("editor.ease")} options={(Object.keys(EASES) as Ease[]).map((value) => ({ value, label: t(`editor.ease.${value}`) }))} onchange={(ease) => set({ ease })} /></Line>
    {#each spec.params as param (param.id)}
      {const value = $derived(by.params[param.id] ?? param.default)}
      {const change = (value: number, done: boolean) => set({ params: { ...by.params, [param.id]: value } }, done)}
      {#if param.choices.length}<Line label={paramName(param)}><Select value={Math.round(value)} label={paramName(param)} options={param.choices.map((choice, value) => ({ value, label: choiceName(choice) }))} onchange={(value) => change(value, true)} /></Line>
      {:else if param.unit === "color"}<Colour label={paramName(param)} value={hex(value)} onchange={(color, done) => change(parseInt(color.slice(1), 16), done)} />
      {:else}<Amount label={paramName(param)} {value} min={param.min} max={param.max} step={param.step} log={param.scale === "log"} unit={param.unit === "x" ? "×" : param.unit} reset={param.default} oninput={change} />{/if}
    {/each}
    <button class="btn" onclick={() => editor.transitionEverywhere(by)}><Icon name="all" size={17} />{t("editor.everyCut")}</button>
  </Part>
{/if}

<style>
  .btn:not(.icon) {
    margin: 6px 0;
  }
</style>
