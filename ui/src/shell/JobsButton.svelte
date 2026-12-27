<script lang="ts">
  import Icon, { type IconName } from "../components/Icon.svelte";
  import Popover from "../components/Popover.svelte";
  import Ticks from "../components/Ticks.svelte";
  import type { Job } from "../lib/api";
  import { call } from "../lib/bridge";
  import { shortSpan } from "../lib/format";
  import { percent } from "../lib/format";
  import { t, tn } from "../lib/i18n.svelte";
  import { openClip } from "../lib/actions";
  import { app, attempt, describe, dismissJob } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";

  let button = $state<HTMLElement | null>(null);
  let open = $state(false);

  const ICONS: Record<Job["kind"], [IconName, string]> = { export: ["export", "--export"], fit: ["copy", "--accent-text"], download: ["import", "--import"], import: ["import", "--import"], tools: ["import", "--dim"], save: ["save", "--accent-text"] };
  const shown = $derived(app.jobs.filter((job) => job.state !== "cancelled").toReversed());
  const busy = $derived(shown.filter((job) => job.state === "running" || job.state === "waiting"));
  const progress = $derived(busy.length ? busy.reduce((sum, job) => sum + job.progress, 0) / busy.length : 1);
  const failed = $derived(shown.some((job) => job.state === "failed"));

  $effect(() => {
    if (!shown.length) open = false;
  });

  const cancel = (job: Job) => attempt(call("cancel_job", { id: job.id })).then(() => dismissJob(job.id));

  function line(job: Job): string {
    if (job.state === "failed") return describe(job.error);
    if (job.state === "done") return job.kind === "fit" ? t("job.copied") : t("job.done");
    if (job.state === "waiting") return t("job.waiting");
    return [t(`job.${job.kind}`), percent(job.progress), job.left ? t("job.left", { time: shortSpan(job.left) }) : null].filter(Boolean).join(" · ");
  }
</script>

{#if shown.length}
  <button
    class={["btn bare jobs", { failed }]}
    bind:this={button}
    aria-expanded={open}
    aria-label={busy.length ? tn("job.running", busy.length) : t("job.finished")}
    {@attach tip(busy.length ? tn("job.running", busy.length) : t("job.finished"))}
    onclick={() => (open = !open)}
  >
    {#if busy.length}<span class="gauge"><Ticks value={progress} height={9} alive /></span><span class="num">{percent(progress)}</span>
    {:else}<Icon name={failed ? "warning" : "check"} />{/if}
  </button>
{/if}

{#if open && button}
  <Popover anchor={button} label={t("job.title")} end width={350} onclose={() => (open = false)}>
    <ul>
      {#each shown as job (job.id)}
        <li>
          <span class="tile" style:--tint="var({job.state === "failed" ? "--bad" : job.state === "done" ? "--good" : ICONS[job.kind][1]})"><Icon name={job.state === "failed" ? "warning" : job.state === "done" ? "check" : ICONS[job.kind][0]} /></span>
          <div class="grow">
            <strong class="cut">{job.title || t(`job.${job.kind}`)}</strong>
            {#if job.state === "running"}<Ticks value={job.progress} height={6} alive />{/if}
            <small class={["num", job.state === "failed" ? "bad" : "dim"]}>{line(job)}</small>
          </div>
          {#if job.state === "done" && job.clips.length === 1 && app.clipById.has(job.clips[0])}
            <button class="btn bare" onclick={() => ((open = false), openClip(job.clips[0]))}>{t("action.open")}</button>
          {/if}
          <button class="btn icon bare" aria-label={job.state === "running" ? t("action.cancel") : t("action.dismiss")} onclick={() => (job.state === "running" || job.state === "waiting" ? cancel(job) : dismissJob(job.id))}><Icon name="close" size={16} /></button>
        </li>
      {/each}
    </ul>
  </Popover>
{/if}

<style>
  .jobs {
    padding: 0 10px;
  }
  .failed {
    color: var(--bad);
  }
  .gauge {
    width: 54px;
  }
  ul {
    display: grid;
    gap: 12px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 11px;
  }
  div {
    display: grid;
    gap: 3px;
  }
  small {
    font-size: 12.5px;
  }
</style>
