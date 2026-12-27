<script lang="ts">
  // The picture effects of the selected clip.
  import { untrack } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import type { Animated, ParamSpec, PictureClip, PictureEffect } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { catalog, choiceName, effectAbout, effectName, paramName } from "../catalog.svelte";
  import * as edit from "../edit";
  import { editor } from "../editor.svelte";
  import { colorAt, still } from "../scene";
  import Colour from "./Colour.svelte";
  import Keyed from "./Keyed.svelte";
  import Line from "./Line.svelte";
  import Stack from "./Stack.svelte";

  let { clip }: { clip: PictureClip } = $props();

  let open = $state<number | null>(untrack(() => (clip.effects.length === 1 ? 0 : null)));
  const nameOf = (effect: PictureEffect) => {
    const spec = catalog.effect(effect.kind);
    return spec ? effectName(spec) : effect.kind;
  };
  // One that was just added is the one to work on.
  let count = untrack(() => clip.effects.length);
  $effect(() => {
    if (clip.effects.length > count) open = clip.effects.length - 1;
    count = clip.effects.length;
  });
  /** Effects that sit somewhere on the picture are moved there. */
  const hasPlace = (effect: PictureEffect) => !!catalog.effect(effect.kind)?.params.some((param) => param.id === "y" && param.unit === "%");
  $effect(() => {
    const effect = open === null ? undefined : clip.effects[open];
    editor.aiming = effect?.enabled && hasPlace(effect) ? open : null;
    return () => (editor.aiming = null);
  });

  const at = $derived(Math.min(clip.length, Math.max(0, editor.now - clip.start)));
  const setAll = (effects: PictureEffect[]) => editor.changePicture(clip.id, (one) => ({ ...one, effects }));
  function set(index: number, param: ParamSpec, change: (animated: Animated, at: number) => Animated, done: boolean) {
    editor.changePicture(clip.id, (one) => {
      const effect = one.effects[index];
      return { ...one, effects: one.effects.with(index, { ...effect, params: { ...effect.params, [param.id]: change(effect.params[param.id] ?? still(param.default), Math.min(one.length, Math.max(0, editor.now - one.start))) } }) };
    }, done);
  }
  const hex = (value: number) => `#${Math.round(value).toString(16).padStart(6, "0")}`;
</script>

<div class="effects">
  {#if clip.effects.length}
    <Stack items={clip.effects} {nameOf} bind:open onchange={setAll}>
      {#snippet body(effect, index)}
        {const spec = $derived(catalog.effect(effect.kind))}
        {#if spec}
          <p class="faint minor">{effectAbout(spec)}</p>
          {#each spec.params as param (param.id)}
            {const animated = $derived(effect.params[param.id] ?? still(param.default))}
            {#if param.choices.length}
              <Line label={paramName(param)}><Select value={Math.round(animated.value)} label={paramName(param)} options={param.choices.map((choice, value) => ({ value, label: choiceName(choice) }))} onchange={(value) => set(index, param, () => still(value), true)} /></Line>
            {:else if param.unit === "color"}
              <Colour label={paramName(param)} value={hex(colorAt(animated, at))} onchange={(color, done) => set(index, param, (one, at) => edit.setValue(one, at, parseInt(color.slice(1), 16)), done)} />
            {:else}
              <Keyed label={paramName(param)} {animated} start={clip.start} length={clip.length} min={param.min} max={param.max} step={param.step} log={param.scale === "log"} unit={param.unit === "x" ? "×" : param.unit} reset={param.default} onchange={(change, done) => set(index, param, change, done)} />
            {/if}
          {/each}
          {#if !spec.params.length}<p class="faint minor">{t("editor.noNumbers")}</p>{/if}
        {/if}
      {/snippet}
    </Stack>
  {:else}
    <p class="dim">{t("editor.noEffects")}</p>
  {/if}
  <div class="row">
    <button class="btn" onclick={() => editor.show("effects")}><Icon name="plus" size={17} />{t("editor.addEffect")}</button>
    {#if clip.effects.length > 1}
      {const all = $derived(clip.effects.some((effect) => effect.enabled))}
      <button class="btn bare icon" aria-label={all ? t("editor.allOff") : t("editor.allOn")} {@attach tip(all ? t("editor.allOff") : t("editor.allOn"))} onclick={() => setAll(clip.effects.map((effect) => ({ ...effect, enabled: !all })))}><Icon name={all ? "eye" : "eyeOff"} size={17} /></button>
      <button class="btn bare icon" aria-label={t("editor.removeEffects")} {@attach tip(t("editor.removeEffects"))} onclick={() => setAll([])}><Icon name="trash" size={17} /></button>
    {/if}
  </div>
</div>

<style>
  .effects {
    display: grid;
    gap: 12px;
    padding-top: 12px;
  }
  .row {
    gap: 4px;
  }
</style>
