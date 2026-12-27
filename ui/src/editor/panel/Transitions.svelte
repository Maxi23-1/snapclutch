<script lang="ts">
  // Ways from one clip to the next. They are dragged onto a cut, or added at the closest one with a click.
  import { onMount } from "svelte";
  import type { ShaderSpec } from "../../lib/api";
  import { t } from "../../lib/i18n.svelte";
  import { openContextMenu } from "../../lib/menu.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { carry } from "../carry";
  import { catalog, groupName, transitionName } from "../catalog.svelte";
  import { transitionOf } from "../effects";
  import { editor, fitTransition } from "../editor.svelte";
  import { samples } from "../samples.svelte";
  import type { Landing } from "../ui.svelte";
  import Panel from "./Panel.svelte";

  onMount(() => {
    let open = true;
    catalog.load().then((all) => (open ? samples.open(all) : undefined));
    return () => {
      open = false;
      samples.close();
    };
  });
  const groups = $derived.by(() => {
    const found = new Map<string, ShaderSpec[]>();
    for (const spec of catalog.all?.transitions ?? []) found.set(spec.group, [...(found.get(spec.group) ?? []), spec]);
    return [...found];
  });

  function add(spec: ShaderSpec, at?: Landing) {
    const by = transitionOf(spec);
    const clip = at?.clip && editor.project?.pictures.flatMap((track) => track.clips).find((one) => one.id === at.clip);
    if (!clip) return at ? undefined : editor.addTransition(by);
    editor.setTransition(clip.id, at.end, fitTransition(by, clip));
    editor.joint = { clip: clip.id, side: at.end };
    editor.select([clip.id]);
  }
</script>

<Panel>
  <p class="faint minor">{t("editor.transitionsAbout")}</p>
  {#each groups as [group, specs] (group)}
    <h3>{groupName(group)}</h3>
    <ul class="cards">
      {#each specs as spec (spec.kind)}
        <li>
          <button
            class="card"
            data-card
            aria-label={t("editor.addNamed", { name: transitionName(spec) })}
            {@attach tip(spec.about)}
            onpointerdown={(event) => carry(event, { title: transitionName(spec), picture: null, duration: null, as: "transition" }, (at) => add(spec, at), () => add(spec))}
            onkeydown={(event) => (event.key === "Enter" || event.key === " ") && add(spec)}
            oncontextmenu={(event) => openContextMenu(event, () => [
              { label: t("editor.atCut"), icon: "plus", run: () => add(spec) },
              { label: t("editor.everyCut"), icon: "all", run: () => editor.transitionEverywhere(transitionOf(spec)) },
            ])}
          >
            <span class="shot"><canvas {@attach samples.tile({ transition: transitionOf(spec) })}></canvas></span>
            <span class="cut">{transitionName(spec)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/each}
</Panel>
