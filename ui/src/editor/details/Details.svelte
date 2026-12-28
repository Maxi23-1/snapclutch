<script lang="ts">
  // The right side: the numbers of what is selected, or of the whole video if nothing is.
  import type { Key } from "../../lib/i18n.svelte";
  import { t, tn } from "../../lib/i18n.svelte";
  import { editor, type Tab } from "../editor.svelte";
  import CanvasTab from "./CanvasTab.svelte";
  import EffectsTab from "./EffectsTab.svelte";
  import Marks from "./Marks.svelte";
  import MixTab from "./MixTab.svelte";
  import PictureTab from "./PictureTab.svelte";
  import SoundTab from "./SoundTab.svelte";

  const clip = $derived(editor.picture);
  const tabs = $derived.by((): [Tab, Key][] => {
    if (!editor.clips.size) return [["canvas", "editor.tab.canvas"], ["mix", "editor.tab.mix"]];
    if (!clip) return [["sound", "editor.tab.sound"]];
    const { type } = clip.content;
    return [["picture", type === "text" ? "editor.text" : type === "adjust" ? "editor.adjust" : "editor.tab.picture"], ["effects", "editor.panel.effects"], ...(type === "media" ? [["sound", "editor.tab.sound"] as [Tab, Key]] : [])];
  });
  const tab = $derived(tabs.some(([id]) => id === editor.tab) ? editor.tab : tabs[0][0]);
  const name = $derived(editor.chosen.length > 1 && !(editor.pictures.length < 2 && editor.isLinked) ? tn("editor.selected", editor.chosen.length) : "");
</script>

<aside aria-label={t("player.details")} data-tour="details">
  <div class="tabs" role="tablist">
    {#each tabs as [id, label] (id)}<button role="tab" aria-selected={tab === id} onclick={() => (editor.tab = id)}>{t(label)}</button>{/each}
    {#if name}<span class="faint minor cut">{name}</span>{/if}
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" onpointerdown={(event) => (event.target as Element).closest("input[type=range]") && addEventListener("pointerup", () => setTimeout(() => editor.settle()), { once: true })}>
    {#if tab === "canvas"}{#if editor.project?.markers.length}<Marks />{/if}<CanvasTab />
    {:else if tab === "mix"}<MixTab />
    {:else if tab === "sound"}<SoundTab />
    {:else if clip}{#key clip.id}{#if tab === "effects"}<EffectsTab {clip} />{:else}<PictureTab {clip} />{/if}{/key}{/if}
  </div>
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
    display: flex;
    align-items: center;
    gap: 2px;
    height: 48px;
    padding: 6px 10px 0;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    height: 100%;
    padding: 0 8px;
    color: var(--faint);
    font-size: 14.5px;
    font-weight: 620;
    white-space: nowrap;
    transition: color var(--quick);
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button[aria-selected="true"] {
    color: var(--text);
    box-shadow: inset 0 -2px 0 var(--accent-line);
  }
  .tabs span {
    margin-inline-start: auto;
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 0 8px 0 18px;
    overflow-y: scroll;
  }
</style>
