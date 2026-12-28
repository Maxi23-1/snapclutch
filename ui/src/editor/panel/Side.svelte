<script lang="ts">
  // What can be put into the project.
  import Icon, { type IconName } from "../../components/Icon.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { editor, type Panel } from "../editor.svelte";
  import Clips from "./Clips.svelte";
  import Effects from "./Effects.svelte";
  import Online from "./Online.svelte";
  import Texts from "./Texts.svelte";
  import Transitions from "./Transitions.svelte";

  const PANELS: { id: Panel; icon: IconName }[] = [
    { id: "clips", icon: "library" },
    { id: "online", icon: "discover" },
    { id: "texts", icon: "text" },
    { id: "effects", icon: "wand" },
    { id: "transitions", icon: "transition" },
  ];
</script>

<aside aria-label={t("editor.side")} data-tour="side">
  <div class="tabs" role="tablist">
    {#each PANELS as { id, icon } (id)}
      <button role="tab" aria-selected={editor.panel === id} onclick={() => editor.show(id)}><Icon name={icon} size={18} /><span class="cut">{t(`editor.panel.${id}`)}</span></button>
    {/each}
  </div>
  {#if editor.panel === "online"}<Online />
  {:else if editor.panel === "texts"}<Texts />
  {:else if editor.panel === "effects"}<Effects />
  {:else if editor.panel === "transitions"}<Transitions />
  {:else}<Clips />{/if}
</aside>

<style>
  aside {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--chrome);
  }
  .tabs {
    flex: none;
    display: grid;
    grid-template-columns: repeat(5, auto);
    padding: 6px 8px 0;
  }
  .tabs button {
    display: grid;
    justify-items: center;
    gap: 3px;
    min-width: 0;
    padding: 7px 3px 6px;
    border-radius: var(--r1);
    color: var(--faint);
    transition: color var(--quick);
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button[aria-selected="true"] {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .tabs span {
    max-width: 100%;
    font-size: 11.5px;
    line-height: 1.25;
    font-weight: 560;
    text-align: center;
    white-space: normal;
    text-wrap: balance;
  }
  /* Its long words come without spaces to break at. */
  .tabs span:lang(ja) {
    font-size: 10.5px;
    overflow-wrap: anywhere;
  }
</style>
