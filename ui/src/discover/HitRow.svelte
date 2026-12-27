<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import Ticks from "../components/Ticks.svelte";
  import type { Hit, Id } from "../lib/api";
  import { call } from "../lib/bridge";
  import { clock } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { app, attempt, toast } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import { sourceColour } from "./sources";

  let { hit, video, playing, onplay, onended }: { hit: Hit; video: boolean; playing: { url: string | null; video: boolean } | null; onplay: () => void; onended: () => void } = $props();

  let share = $state(0);
  let job = $state<Id | null>(null);
  let adding = $state(false);
  let inProject = $state(false);
  let broken = $state(false);
  const now = $derived(app.jobs.find((one) => one.id === job));
  const added = $derived(now?.state === "done");
  const about = $derived([hit.author, hit.duration && !video ? clock(hit.duration) : null, hit.license].filter(Boolean).join(" · "));

  $effect(() => {
    if (!playing) share = 0;
  });

  const add = async () => (job = (await attempt(call("download", { hit, video }))) ?? null);

  async function addToProject() {
    adding = true;
    const media = await attempt(call("project_add", { from: { type: "hit", hit, video } }));
    adding = false;
    if (!media) return;
    app.arrivals.push(media);
    inProject = true;
    toast(t("discover.addedProject"), { tone: "good" });
  }
  const quiet = (element: HTMLMediaElement) => {
    element.volume = 0.5;
    element.play().catch(() => {});
  };
</script>

<li class={{ video, on: playing }} style:--tint={sourceColour(hit.source)}>
  <button class="picture" aria-label={playing ? t("discover.stop") : video ? t("discover.watch", { title: hit.title }) : t("discover.play", { title: hit.title })} onclick={onplay}>
    {#if hit.thumbnail && !broken}<img src={hit.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => (broken = true)} />{/if}
    {#if playing?.url && playing.video}<!-- svelte-ignore a11y_media_has_caption --><video src={playing.url} playsinline {@attach quiet} {onended} ontimeupdate={(event) => (share = event.currentTarget.currentTime / event.currentTarget.duration || 0)}></video>{/if}
    <span class="sign"><Icon name={playing ? "pause" : "play"} size={video ? 20 : 16} /></span>
    {#if video && hit.duration}<span class="time num">{clock(hit.duration)}</span>{/if}
  </button>
  {#if playing?.url && !playing.video}<audio src={playing.url} {@attach quiet} {onended} ontimeupdate={(event) => (share = event.currentTarget.currentTime / event.currentTarget.duration || 0)}></audio>{/if}
  <div class="words grow">
    <strong class="cut" dir="auto">{hit.title}</strong>
    {#if playing}<span class="progress"><Ticks value={playing.url ? share : null} height={7} /></span>
    {:else}<small class="dim cut" dir="auto">{about}</small>{/if}
  </div>
  <div class="acts">
    <button class="btn icon bare more" aria-label={t("discover.website")} {@attach tip(t("discover.website"))} onclick={() => call("open_link", { url: hit.pageUrl })}><Icon name="external" size={16} /></button>
    {#if app.project}
      {const name = $derived(app.project.name || t("discover.untitled"))}
      <button class="btn icon bare" disabled={adding || inProject} aria-label={t("discover.addProject", { name })} {@attach tip(t("discover.addProject", { name }))} onclick={addToProject}><Icon name={inProject ? "check" : "editor"} /></button>
    {/if}
    <button class={["btn add", { added }]} disabled={job !== null && now?.state !== "failed"} aria-label={added ? t("discover.added") : t("discover.addLibrary")} {@attach tip(t("discover.addLibrary"))} onclick={add}>
      {#if job && !added && now?.state !== "failed"}<span class="gauge"><Ticks value={now?.progress ?? null} height={8} alive /></span>
      {:else}<Icon name={added ? "check" : "plus"} />{/if}
    </button>
  </div>
</li>

<style>
  li {
    display: flex;
    align-items: center;
    gap: 13px;
    min-width: 0;
    padding: 6px 8px 6px 6px;
    margin-inline: -6px;
    border-radius: var(--r1);
    transition: background var(--quick);
  }
  li:hover,
  .on {
    background: var(--card);
  }
  .picture {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--r1);
    background: color-mix(in srgb, var(--tint) 20%, var(--card));
    overflow: hidden;
  }
  img,
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .sign {
    position: relative;
    display: grid;
    place-items: center;
  }
  li:not(.video) img + .sign,
  .video .sign {
    padding: 7px;
    border-radius: var(--r1);
    background: rgb(8 9 10 / 0.66);
    color: #fff;
  }
  .words {
    display: grid;
    gap: 1px;
  }
  strong {
    font-weight: 600;
  }
  small {
    font-size: 13px;
    min-height: 1.4em;
  }
  .progress {
    display: grid;
    align-items: center;
    height: 1.31em;
    max-width: 300px;
  }
  .acts {
    display: flex;
    gap: 2px;
  }
  .more {
    opacity: 0;
  }
  li:hover .more,
  .more:focus-visible {
    opacity: 1;
  }
  .add {
    width: 44px;
    padding: 0;
  }
  li:hover .add:not(:hover) {
    background: var(--hover);
  }
  .add:hover {
    background: var(--accent);
    color: var(--on-accent);
  }
  .added {
    color: var(--good);
    opacity: 1;
  }
  .gauge {
    width: 28px;
  }
  /* With a picture that is worth looking at. */
  .video {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px;
    margin: 0;
    padding: 0;
    background: none;
  }
  .video .picture {
    grid-column: 1 / -1;
    width: 100%;
    height: auto;
    aspect-ratio: 16 / 9;
    border-radius: var(--r2);
  }
  /* On the picture, so that the title has the room. */
  .video .more {
    position: absolute;
    top: 6px;
    inset-inline-end: 6px;
    background: rgb(8 9 10 / 0.66);
    color: #fff;
  }
  .video .sign {
    opacity: 0;
    transition: opacity var(--quick);
  }
  .video .picture:is(:hover, :focus-visible) .sign {
    opacity: 1;
  }
  .time {
    position: absolute;
    inset-inline-end: 7px;
    bottom: 7px;
    padding: 1px 6px;
    border-radius: calc(var(--round) * 8px);
    background: rgb(8 9 10 / 0.78);
    color: #fff;
    font-size: 12px;
    font-weight: 620;
  }
</style>
