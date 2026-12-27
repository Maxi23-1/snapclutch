<script lang="ts">
  // Shown when a clip would have to look bad to fit. Says how large it needs to be and offers ways out.
  import Icon from "../components/Icon.svelte";
  import Modal from "../components/Modal.svelte";
  import { copyToFit, exportCut } from "../lib/actions";
  import type { FitPlan } from "../lib/api";
  import { bytes, clock, megabytes } from "../lib/format";
  import { number, t, tn } from "../lib/i18n.svelte";
  import { presetName } from "../library/menus";
  import { app } from "../lib/state.svelte";
  import type { Cut } from "../lib/sheets.svelte";

  let { cut, mb, plan, shorten, onclose }: { cut: Cut; mb: number; plan: FitPlan; shorten?: (seconds: number) => void; onclose: () => void } = $props();

  const MB = 1024 * 1024;
  const length = $derived(cut.to - cut.from);
  /** Whole seconds that would still fit. */
  const longest = $derived(Math.floor((length * plan.targetBytes) / plan.minimumBytes));
  const needed = $derived(Math.ceil(plan.minimumBytes / MB / (1 - app.settings.export.margin)));
  /** The next preset that is large enough, or just the size itself. */
  const larger = $derived(app.settings.export.presets.filter((preset) => preset.mb >= needed).sort((a, b) => a.mb - b.mb)[0] ?? null);

  function split() {
    onclose();
    exportCut(cut, { targetMb: mb, split: true, copy: true });
  }
  function enlarge(size: number) {
    onclose();
    copyToFit(cut, size);
  }
  function trim() {
    onclose();
    if (shorten) shorten(longest);
    // The end is what people save a clip for.
    else copyToFit({ ...cut, from: cut.to - longest }, mb);
  }
</script>

<Modal title={t("fit.title", { size: megabytes(mb) })} width={540} {onclose}>
  <p class="dim">{t("fit.text", { length: clock(length), size: bytes(plan.minimumBytes) })}</p>
  <div class="ways">
    <button onclick={split}>
      <span class="tile"><Icon name="split" size={21} /></span>
      <span class="grow"><strong>{tn("fit.split", plan.parts)}</strong><small class="dim">{t("fit.splitText", { length: clock(length / plan.parts), size: megabytes(mb) })}</small></span>
      <span class="mirror"><Icon name="forward" size={16} /></span>
    </button>
    {#if longest >= 3}
      <button onclick={trim}>
        <span class="tile"><Icon name="scissors" size={21} /></span>
        <span class="grow"><strong>{shorten ? t("fit.shorten", { length: clock(longest) }) : t("fit.last", { length: clock(longest) })}</strong><small class="dim">{shorten ? t("fit.shortenText") : t("fit.lastText")}</small></span>
        <span class="mirror"><Icon name="forward" size={16} /></span>
      </button>
    {/if}
    <button onclick={() => enlarge(larger?.mb ?? needed)}>
      <span class="tile"><Icon name="bigger" size={21} /></span>
      <span class="grow"><strong>{t("fit.larger", { size: megabytes(larger?.mb ?? needed) })}</strong><small class="dim">{larger ? t("fit.largerText", { name: presetName(larger.name) }) : t("fit.neededText", { size: number(needed) })}</small></span>
      <span class="mirror"><Icon name="forward" size={16} /></span>
    </button>
  </div>
</Modal>

<style>
  .ways {
    display: grid;
    gap: 8px;
    margin-top: 18px;
  }
  button {
    display: flex;
    align-items: center;
    gap: 15px;
    padding: 13px 15px;
    border-radius: var(--r2);
    background: var(--raised);
    transition: background var(--quick);
  }
  button:hover {
    background: var(--hover);
  }
  .tile {
    width: 40px;
    height: 40px;
  }
  .mirror {
    color: var(--dim);
  }
  strong {
    display: block;
    font-weight: 620;
  }
  small {
    font-size: 13px;
  }
</style>
