<script lang="ts">
  // Effects on a sound, a track or everything: ready-made ones with a click, or one after the other.
  import Icon from "../../components/Icon.svelte";
  import Select from "../../components/Select.svelte";
  import type { EffectConfig } from "../../lib/api";
  import { maybe, t } from "../../lib/i18n.svelte";
  import { openMenu, type MenuItem } from "../../lib/menu.svelte";
  import { catalog, choiceName, groupName, paramName, soundName } from "../catalog.svelte";
  import { newEffect } from "../editor.svelte";
  import Amount from "./Amount.svelte";
  import Line from "./Line.svelte";
  import Stack from "./Stack.svelte";

  let { effects, onchange }: { effects: EffectConfig[]; onchange: (effects: EffectConfig[], done: boolean) => void } = $props();

  let open = $state<number | null>(null);
  let all = $state(false);
  const FEW = 9;
  const presets = $derived(catalog.all?.soundPresets ?? []);
  const nameOf = (effect: EffectConfig) => {
    const spec = catalog.sound(effect.kind);
    return spec ? soundName(spec) : effect.kind;
  };
  const same = (a: EffectConfig[], b: EffectConfig[]) => a.length === b.length && a.every((effect, at) => effect.kind === b[at].kind && Object.entries(b[at].params).every(([id, value]) => Math.abs((effect.params[id] ?? NaN) - value) < 1e-6));

  const items = (): MenuItem[] => {
    const groups = new Map<string, MenuItem[]>();
    for (const spec of catalog.all?.sounds ?? []) {
      const add = () => {
        onchange([...effects, newEffect(spec.kind, Object.fromEntries(spec.params.map((param) => [param.id, param.default])))], true);
        open = effects.length;
      };
      groups.set(spec.group, [...(groups.get(spec.group) ?? []), { label: soundName(spec), run: add }]);
    }
    return [...groups].map(([group, items]) => ({ label: groupName(group), items }));
  };
</script>

<div class="chips" role="group" aria-label={t("editor.readyMade")}>
  {#each presets as preset, at (preset.id)}
    {const on = $derived(same(effects, preset.effects))}
    {#if all || at < FEW || on}<button aria-pressed={on} onclick={() => ((open = null), onchange(on ? [] : structuredClone(preset.effects), true))}>{maybe(`sound.${preset.id}`, preset.name)}</button>{/if}
  {/each}
  <button class="more" onclick={() => (all = !all)}>{all ? t("editor.less") : t("editor.showMore")}</button>
</div>
{#if effects.length}
  <Stack items={effects} {nameOf} bind:open onchange={(next) => onchange(next, true)}>
    {#snippet body(effect, index)}
      {const spec = $derived(catalog.sound(effect.kind))}
      {const set = (id: string, value: number, done: boolean) => onchange(effects.with(index, { ...effect, params: { ...effect.params, [id]: value } }), done)}
      {#if spec}
        <p class="faint minor">{maybe(`sfx.${spec.kind}.about`, spec.about)}</p>
        {#each spec.params as param (param.id)}
          {const value = $derived(effect.params[param.id] ?? param.default)}
          {#if param.choices.length}<Line label={paramName(param)}><Select value={Math.round(value)} label={paramName(param)} options={param.choices.map((choice, value) => ({ value, label: choiceName(choice) }))} onchange={(value) => set(param.id, value, true)} /></Line>
          {:else}<Amount label={paramName(param)} {value} min={param.min} max={param.max} step={param.step} log={param.scale === "log"} unit={param.unit === "x" ? "×" : param.unit} reset={param.default} oninput={(value, done) => set(param.id, value, done)} />{/if}
        {/each}
      {/if}
    {/snippet}
  </Stack>
{/if}
<button class="btn add" onclick={(event) => openMenu(event, items)}><Icon name="plus" size={17} />{t("editor.addEffect")}</button>

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-bottom: 10px;
  }
  .chips button {
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--card);
    color: var(--dim);
    font-size: 13px;
    font-weight: 560;
  }
  .chips button:hover {
    background: var(--raised);
    color: var(--text);
  }
  .chips button[aria-pressed="true"] {
    background: var(--hover);
    color: var(--text);
    box-shadow: inset 0 0 0 1.5px var(--dim);
  }
  .chips .more {
    background: none;
    color: var(--faint);
  }
  .add {
    margin-top: 10px;
  }
</style>
