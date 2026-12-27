<script lang="ts">
  // Looks and single effects, shown on the picture that is on the screen.
  import { onMount } from "svelte";
  import type { PictureEffect, PicturePreset, ShaderSpec } from "../../lib/api";
  import { maybe, t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { carry } from "../carry";
  import { catalog, effectAbout, effectName, groupName } from "../catalog.svelte";
  import { addEffects, effectOf } from "../effects";
  import { editor } from "../editor.svelte";
  import { samples } from "../samples.svelte";
  import type { Landing } from "../ui.svelte";
  import Panel from "./Panel.svelte";

  let query = $state("");
  onMount(() => {
    let open = true;
    catalog.load().then((all) => (open ? samples.open(all) : undefined));
    return () => {
      open = false;
      samples.close();
    };
  });
  // Once the cursor rests somewhere else.
  $effect(() => {
    void [editor.cursor, editor.project];
    if (editor.playing) return;
    const timer = setTimeout(() => samples.look(), 350);
    return () => clearTimeout(timer);
  });

  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const has = (...texts: string[]) => texts.some((text) => plain(text).includes(plain(query.trim())));
  const presetName = (preset: PicturePreset) => maybe(`look.${preset.id}`, preset.name);

  const looks = $derived((catalog.all?.picturePresets ?? []).filter((preset) => has(presetName(preset), preset.name, preset.about)));
  const groups = $derived.by(() => {
    const found = new Map<string, ShaderSpec[]>();
    for (const spec of catalog.all?.pictures ?? []) if (has(effectName(spec), spec.name, effectAbout(spec), groupName(spec.group))) found.set(spec.group, [...(found.get(spec.group) ?? []), spec]);
    return [...found];
  });
</script>

{#snippet card(name: string, about: string, effects: () => PictureEffect[])}
  {const add = (at?: Landing) => addEffects(effects(), at)}
  <li>
    <button class="card" data-card aria-label={t("editor.addNamed", { name })} {@attach tip(about)} onpointerdown={(event) => carry(event, { title: name, picture: null, duration: null, as: "effect" }, add, () => add())} onkeydown={(event) => (event.key === "Enter" || event.key === " ") && add()}>
      <span class="shot"><canvas {@attach samples.tile({ effects: effects() })}></canvas></span>
      <span class="cut">{name}</span>
    </button>
  </li>
{/snippet}

<Panel bind:query placeholder={t("editor.searchEffects")}>
  {#if looks.length}
    <h3>{t("editor.looks")}</h3>
    <ul class="cards">{#each looks as look (look.id)}{@render card(presetName(look), look.about, () => look.effects)}{/each}</ul>
  {/if}
  {#each groups as [group, specs] (group)}
    <h3>{groupName(group)}</h3>
    <ul class="cards">{#each specs as spec (spec.kind)}{@render card(effectName(spec), effectAbout(spec), () => [effectOf(spec)])}{/each}</ul>
  {/each}
  {#if catalog.all && !looks.length && !groups.length}<p class="dim minor">{t("editor.noneFound", { query })}</p>{/if}
</Panel>
