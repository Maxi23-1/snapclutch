<script lang="ts">
  // Light, colours and what was cut out of one picture.
  import Icon from "../../components/Icon.svelte";
  import Toggle from "../../components/Toggle.svelte";
  import Amount from "../../editor/details/Amount.svelte";
  import Line from "../../editor/details/Line.svelte";
  import Part from "../../editor/details/Part.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { NO_ADJUST, isAdjusted, type Adjust, type Cut, type Picture } from "../sheet";
  import { studio } from "../studio.svelte";

  let { picture }: { picture: Picture } = $props();
  const VALUES = ["brightness", "contrast", "saturation", "warmth"] as const;
  const set = (change: Partial<Adjust>, done = true) => studio.edit([picture.id], (one) => ({ ...(one as Picture), adjust: { ...(one as Picture).adjust, ...change } }), done);
  const setCuts = (cuts: Cut[], done = true) => studio.edit([picture.id], (one) => ({ ...(one as Picture), cuts }), done);
</script>

<Part id="image.light" title={t("image.light")}>
  {#snippet end()}{#if isAdjusted(picture.adjust)}<button class="btn icon bare" aria-label={t("action.reset")} {@attach tip(t("action.reset"))} onclick={() => set(NO_ADJUST)}><Icon name="reset" size={16} /></button>{/if}{/snippet}
  {#each VALUES as name (name)}<Amount label={t(`image.${name}`)} value={picture.adjust[name]} min={-1} max={1} times={100} reset={0} oninput={(value, done) => set({ [name]: value }, done)} />{/each}
  <Amount label={t("image.sharpen")} value={picture.adjust.sharpen} min={0} max={1} times={100} reset={0} oninput={(sharpen, done) => set({ sharpen }, done)} />
  <Amount label={t("image.blur")} value={picture.adjust.blur} min={0} max={1} times={100} reset={0} oninput={(blur, done) => set({ blur }, done)} />
  <Line label={t("image.grey")}><Toggle on={picture.adjust.grey} label={t("image.grey")} onchange={(grey) => set({ grey })} /></Line>
</Part>
{#if picture.cuts.length}
  <Part id="image.cuts" title={t("image.cuts")}>
    {#each picture.cuts as cut, index (index)}
      <Amount label={t("image.cutNumber", { n: index + 1 })} value={cut.tolerance} min={0} max={1} times={100} unit="%" reset={0.2} oninput={(tolerance, done) => setCuts(picture.cuts.with(index, { ...cut, tolerance }), done)}>
        {#snippet end()}<button class="btn icon bare small" aria-label={t("action.remove")} {@attach tip(t("action.remove"))} onclick={() => setCuts(picture.cuts.filter((_, at) => at !== index))}><Icon name="close" size={14} /></button>{/snippet}
      </Amount>
    {/each}
  </Part>
{/if}

<style>
  .small {
    width: 26px;
    height: 26px;
    margin-inline-start: 6px;
  }
</style>
