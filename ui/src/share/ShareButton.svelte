<script lang="ts">
  // The main thing to do with a clip: copy it so that it can be sent. The arrow offers other sizes.
  import Icon from "../components/Icon.svelte";
  import { copyFiles, copyToFit, forgetWhenDone } from "../lib/actions";
  import { megabytes, percent } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import type { Cut } from "../lib/sheets.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import SharePanel from "./SharePanel.svelte";

  let { cut, shorten }: { cut: Cut; shorten: (seconds: number) => void } = $props();

  let box = $state<HTMLElement | null>(null);
  let open = $state(false);
  let asking = $state(false);
  const picture = $derived(cut.clip.kind === "screenshot");
  const job = $derived(app.jobByClip.get(cut.clip.id));
  const fit = $derived(job?.kind === "fit" ? job : undefined);
  const busy = $derived(asking || fit?.state === "running" || fit?.state === "waiting");
  const done = $derived(fit?.state === "done");

  $effect(() => {
    if (fit?.state === "done") forgetWhenDone(fit.id);
  });

  async function copy() {
    if (busy) return;
    if (picture) return copyFiles([cut.clip.id]);
    asking = true;
    await copyToFit(cut, undefined, shorten);
    asking = false;
  }
</script>

<div class="share" bind:this={box} data-tour="share">
  <button class="main" onclick={copy} {@attach tip(picture ? t("clip.copyPicture") : t("clip.copyFit", { size: megabytes(app.settings.export.targetMb) }), "KeyC")}>
    {#if busy}<i style:transform="scaleX({1 - (fit?.progress ?? 0)})"></i>{/if}
    <span class="words"><Icon name={done ? "check" : "copy"} /><strong>{done ? t("job.copied") : t("action.copy")}</strong>{#if !picture}<span class="num">{busy ? percent(fit?.progress ?? 0) : megabytes(app.settings.export.targetMb)}</span>{/if}</span>
  </button>
  {#if !picture}<button class="more" aria-label={t("share.title")} aria-expanded={open} {@attach tip(t("share.title"))} onclick={() => (open = !open)}><Icon name="chevron" size={17} /></button>{/if}
</div>
{#if open && box}<SharePanel anchor={box} {cut} {shorten} onclose={() => (open = false)} />{/if}

<style>
  .share {
    display: flex;
    gap: 1px;
    height: 42px;
    border-radius: var(--r1);
    color: var(--on-accent);
    overflow: hidden;
    isolation: isolate;
  }
  .share:focus-within:has(:focus-visible) {
    outline: 2px solid var(--accent-line);
    outline-offset: 2px;
  }
  button {
    background: var(--accent);
    outline: none;
    transition: background var(--quick);
  }
  button:hover {
    background: color-mix(in srgb, var(--accent), white 16%);
  }
  .main {
    position: relative;
    flex: 1;
    min-width: 128px;
    padding: 0 14px;
  }
  /* What is left to do lies darker over it. */
  i {
    position: absolute;
    inset: 0;
    background: rgb(0 0 0 / 0.26);
    transform-origin: right;
    transition: transform 0.15s linear;
  }
  :global([dir="rtl"]) i {
    transform-origin: left;
  }
  .words {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    white-space: nowrap;
  }
  strong {
    font-weight: 700;
  }
  .num {
    opacity: 0.72;
    font-weight: 600;
  }
  .more {
    display: grid;
    place-items: center;
    width: 40px;
  }
</style>
