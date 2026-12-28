<script lang="ts">
  // One click makes the clip small enough for a chat and copies it. The button itself tells how far it is.
  import Icon from "../components/Icon.svelte";
  import type { LibraryClip } from "../lib/api";
  import { copyToFit, forgetWhenDone, whole } from "../lib/actions";
  import { megabytes, percent } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";

  let { clip, wide = true, tour = false }: { clip: LibraryClip; wide?: boolean; tour?: boolean } = $props();

  let asking = $state(false);
  const job = $derived(app.jobByClip.get(clip.id));
  const fit = $derived(job?.kind === "fit" ? job : undefined);
  const mood = $derived(asking || fit?.state === "running" || fit?.state === "waiting" ? "busy" : fit?.state === "done" ? "done" : fit?.state === "failed" ? "failed" : "idle");
  const progress = $derived(fit?.progress ?? 0);
  const text = $derived(mood === "busy" ? percent(progress) : mood === "done" ? t("job.copied") : mood === "failed" ? t("job.failed") : t("action.copy"));
  const hint = $derived(clip.kind === "screenshot" ? t("clip.copyPicture") : t("clip.copyFit", { size: megabytes(app.settings.export.targetMb) }));

  $effect(() => {
    if (fit?.state === "done") forgetWhenDone(fit.id);
  });

  async function copy(event: MouseEvent) {
    event.stopPropagation();
    if (mood === "busy") return;
    asking = true;
    await copyToFit(whole(clip));
    asking = false;
  }
</script>

<button class={["copy", mood, { wide }]} tabindex="-1" data-tour={tour ? "copy" : undefined} aria-label="{text}. {hint}" onclick={copy} onpointerdown={(event) => event.stopPropagation()} {@attach tip(hint, "KeyC")}>
  {#if mood === "busy"}<i style:transform="scaleX({progress})"></i>{/if}
  <Icon name={mood === "done" ? "check" : mood === "failed" ? "warning" : "copy"} size={17} />
  {#if wide || mood === "busy"}<span class="num">{text}</span>{/if}
</button>
<span class="hidden-text" role="status">{mood === "done" ? t("job.copied") : ""}</span>

<style>
  .copy {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    flex: none;
    min-width: var(--control);
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r1);
    background: var(--raised);
    color: var(--dim);
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    transition:
      background var(--quick),
      color var(--quick);
  }
  .wide {
    padding: 0 10px 0 8px;
  }
  .copy:hover {
    background: color-mix(in srgb, var(--accent) 20%, var(--raised));
    color: var(--accent-text);
  }
  .busy,
  .busy:hover {
    color: var(--text);
  }
  .copy > :global(svg),
  .copy > span {
    position: relative;
  }
  i {
    position: absolute;
    inset: 0;
    background: color-mix(in srgb, var(--accent) 38%, transparent);
    transform-origin: left;
    transition: transform 0.15s linear;
  }
  :global([dir="rtl"]) i {
    transform-origin: right;
  }
  .done,
  .done:hover {
    background: color-mix(in srgb, var(--good) 16%, var(--card));
    color: var(--good);
  }
  .failed {
    color: var(--bad);
  }
</style>
