<script lang="ts">
  // How fast the project goes: typed in, tapped, or taken from a sound. Beats and bars on the timeline
  // follow from it, and clips snap to them.
  import Icon from "../components/Icon.svelte";
  import Popover from "../components/Popover.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { number, t } from "../lib/i18n.svelte";
  import { editor } from "./editor.svelte";
  import { isStill } from "./frames";
  import { FASTEST, SLOWEST, firstBar, tapped, tidyBpm } from "./tempo";

  let { anchor, onclose }: { anchor: HTMLElement; onclose: () => void } = $props();

  const USUAL = 120;
  /** After a pause this long, taps are counted anew. */
  const PAUSE = 2000;
  let taps: number[] = [];
  const { tempo } = $derived(editor);

  const set = (bpm: number) => editor.setTempo({ bpm: Math.min(FASTEST, Math.max(SLOWEST, bpm)), start: tempo?.start ?? 0 });
  const step = (by: number) => set((tempo ? Math.round(tempo.bpm) : USUAL) + by);

  function typed(input: HTMLInputElement) {
    const bpm = Number(input.value.replace(",", "."));
    if (input.value.trim() && Number.isFinite(bpm) && bpm > 0) set(tidyBpm(bpm));
    input.value = tempo ? number(tempo.bpm, 1) : "";
  }
  function tap(pad: HTMLElement) {
    const now = performance.now();
    taps = [...(taps.length && now - taps.at(-1)! < PAUSE ? taps.slice(-11) : []), now];
    const bpm = tapped(taps);
    if (bpm) set(bpm);
    if (!isStill()) pad.animate([{ scale: 0.96 }, { scale: 1 }], { duration: 200, easing: "ease-out" });
  }
</script>

<Popover {anchor} label={t("editor.tempo")} end width={296} {onclose}>
  <div class="tempo">
    <div class="speed">
      <button class="btn icon" aria-label={t("editor.slower")} onclick={() => step(-1)}><Icon name="minus" /></button>
      <label>
        <input class="num" inputmode="decimal" value={tempo ? number(tempo.bpm, 1) : ""} placeholder={String(USUAL)} aria-label={t("editor.bpm")} onchange={(event) => typed(event.currentTarget)} onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()} />
        <span class="faint minor">{t("editor.bpm")}</span>
      </label>
      <button class="btn icon" aria-label={t("editor.faster")} onclick={() => step(1)}><Icon name="plus" /></button>
    </div>
    <button class="tap" onpointerdown={(event) => event.button === 0 && (event.preventDefault(), tap(event.currentTarget))} onkeydown={(event) => (event.key === "Enter" || event.key === " ") && !event.repeat && (event.preventDefault(), event.stopPropagation(), tap(event.currentTarget))}>
      <strong>{t("editor.tap")}</strong><small class="dim">{t("editor.tapAbout")}</small>
    </button>
    <button class="btn" disabled={!editor.sounds.length || !!editor.busy} onclick={() => editor.takeTempo()}><Icon name="music" size={17} />{t("editor.takeTempo")}</button>
    {#if tempo}
      {const start = $derived(firstBar(tempo.bpm, editor.cursor))}
      <button class="btn" disabled={Math.abs(start - tempo.start) < 1e-4} onclick={() => editor.setTempo({ ...tempo, start })}><Icon name="line" size={17} />{t("editor.barHere")}</button>
      <div class="row"><span class="grow">{t("editor.showBeats")}</span><Toggle on={editor.grid} label={t("editor.showBeats")} onchange={(on) => (editor.grid = on)} /></div>
      <button class="btn bare" onclick={() => editor.setTempo(null)}>{t("editor.noTempo")}</button>
    {/if}
  </div>
</Popover>

<style>
  .tempo {
    display: grid;
    gap: 8px;
  }
  .speed {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  label {
    display: grid;
    justify-items: center;
  }
  input {
    width: 130px;
    border: 0;
    border-radius: var(--r1);
    background: none;
    font-size: 34px;
    font-weight: 700;
    line-height: 1.15;
    text-align: center;
    user-select: text;
  }
  input:hover,
  input:focus {
    background: var(--raised);
    outline: none;
  }
  input::placeholder {
    color: var(--faint);
  }
  .tap {
    display: grid;
    justify-items: center;
    gap: 1px;
    padding: 14px;
    border-radius: var(--r1);
    background: var(--raised);
  }
  .tap:hover {
    background: var(--hover);
  }
  .row {
    padding: 4px 2px;
  }
</style>
