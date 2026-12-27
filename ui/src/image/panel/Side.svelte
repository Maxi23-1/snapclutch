<script lang="ts">
  // What can be brought into the picture.
  import Icon, { type IconName } from "../../components/Icon.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { studio, type Panel } from "../studio.svelte";
  import Library from "./Library.svelte";
  import Online from "./Online.svelte";
  import Stickers from "./Stickers.svelte";

  const PANELS: { id: Panel; icon: IconName }[] = [{ id: "library", icon: "library" }, { id: "online", icon: "discover" }, { id: "stickers", icon: "smile" }];
</script>

<aside aria-label={t("image.add")}>
  <div class="tabs" role="tablist">
    {#each PANELS as { id, icon } (id)}<button role="tab" aria-selected={studio.panel === id} onclick={() => {
        if (studio.panel !== id) studio.show(id);
        if (id === "online") studio.asked = "online";
      }}><Icon name={icon} size={18} /><span class="cut">{t(`image.panel.${id}`)}</span></button>{/each}
    <button class="close" aria-label={t("action.close")} {@attach tip(t("action.close"))} onclick={() => studio.show(null)}><Icon name="close" size={16} /></button>
  </div>
  {#if studio.panel === "online"}<Online />{:else if studio.panel === "stickers"}<Stickers />{:else}<Library />{/if}
</aside>

<style>
  aside {
    flex: none;
    display: flex;
    flex-direction: column;
    width: 280px;
    min-height: 0;
    background: var(--chrome);
    border-inline-end: 1px solid var(--line);
  }
  .tabs {
    flex: none;
    display: grid;
    grid-template-columns: repeat(3, 1fr) auto;
    gap: 2px;
    padding: 6px 6px 0 8px;
  }
  .tabs button {
    display: grid;
    justify-items: center;
    gap: 3px;
    min-width: 0;
    padding: 7px 5px 6px;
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
  .tabs .close {
    align-self: start;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
  }
  .tabs span {
    max-width: 100%;
    font-size: 11.5px;
    font-weight: 560;
  }
</style>
