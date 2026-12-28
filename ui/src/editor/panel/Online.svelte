<script lang="ts">
  // Finds sounds and videos, or opens a link, and brings them straight to the timeline.
  import { onMount } from "svelte";
  import Icon from "../../components/Icon.svelte";
  import Segments from "../../components/Segments.svelte";
  import Ticks from "../../components/Ticks.svelte";
  import type { Hit } from "../../lib/api";
  import { address, call } from "../../lib/bridge";
  import { finder, isLink } from "../../lib/finder.svelte";
  import { clock } from "../../lib/format";
  import { t } from "../../lib/i18n.svelte";
  import { openContextMenu } from "../../lib/menu.svelte";
  import { app, attempt, describe } from "../../lib/state.svelte";
  import { tip } from "../../lib/tip.svelte";
  import { carry } from "../carry";
  import { editor } from "../editor.svelte";
  import { ui, type Landing } from "../ui.svelte";

  let field = $state<HTMLInputElement | null>(null);
  onMount(() => void attempt(finder.open()));
  $effect(() => {
    if (ui.asked !== "online" || !field) return;
    ui.asked = null;
    field.focus();
    field.select();
  });

  const busy = $derived(finder.resolving || finder.shelves.some((shelf) => shelf.loading));
  const tools = $derived(app.jobs.find((job) => job.kind === "tools" && job.state === "running"));
  const shelves = $derived(finder.shelves.filter((shelf) => (!finder.only || shelf.source.id === finder.only) && (shelf.hits.length || shelf.error)));
  const FEW = 5;

  let playing = $state.raw<{ key: string; url: string | null } | null>(null);
  let broken = $state.raw(new Set<string>());
  const keyOf = (hit: Hit) => `${hit.source} ${hit.id}`;

  async function play(hit: Hit) {
    const key = keyOf(hit);
    if (playing?.key === key) return void (playing = null);
    editor.pause();
    // A pasted link may lead anywhere, so the window does not load it by itself.
    const direct = finder.video || hit.source === "link" ? null : hit.audioUrl;
    playing = { key, url: direct };
    if (direct) return;
    const found = await attempt(call("preview", { hit, video: finder.video }));
    if (playing?.key === key) playing = found ? { key, url: address(found) } : null;
  }
  // Two sounds at once would only be noise.
  $effect(() => {
    if (editor.playing) playing = null;
  });
  const quiet = (element: HTMLMediaElement) => {
    element.volume = 0.5;
    element.play().catch(() => {});
  };

  function setVideo(video: boolean) {
    finder.video = video;
    finder.only = null;
    playing = null;
    if (finder.asked) finder.search();
  }
  function add(hit: Hit, at?: Landing) {
    playing = null;
    // A video that is let go on the sounds is only wanted for its sound.
    const video = finder.video && at?.side !== "sounds";
    editor.addHit(hit, video, at ? { at: at.at, track: at.track, side: at.side } : {});
  }
</script>

{#snippet row(hit: Hit)}
  {const on = $derived(playing?.key === keyOf(hit))}
  <li>
    <div
      class={["hit", { on }]}
      role="group"
      aria-label={hit.title}
      onpointerdown={(event) => carry(event, { title: hit.title, picture: hit.thumbnail, duration: hit.duration, as: finder.video ? "video" : "sound" }, (at) => add(hit, at))}
      ondblclick={() => add(hit)}
      oncontextmenu={(event) => openContextMenu(event, () => [
        { label: t("editor.asVideo"), icon: "recording", run: () => void editor.addHit(hit, true) },
        { label: t("editor.onlySound"), icon: "music", run: () => void editor.addHit(hit, false) },
        { label: t("discover.website"), icon: "external", divided: true, run: () => void call("open_link", { url: hit.pageUrl }) },
      ])}
    >
      <button class="picture" aria-label={on ? t("discover.stop") : t("discover.play", { title: hit.title })} onclick={() => play(hit)}>
        {#if hit.thumbnail && !broken.has(keyOf(hit))}<img src={hit.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => (broken = new Set([...broken, keyOf(hit)]))} />{/if}
        {#if on && playing?.url && finder.video}<!-- svelte-ignore a11y_media_has_caption --><video src={playing.url} playsinline {@attach quiet} onended={() => (playing = null)}></video>{/if}
        <span class="sign"><Icon name={on ? "pause" : "play"} size={15} /></span>
      </button>
      {#if on && playing?.url && !finder.video}<audio src={playing.url} {@attach quiet} onended={() => (playing = null)}></audio>{/if}
      <div class="grow">
        <strong class="cut" dir="auto">{hit.title}</strong>
        <small class="faint cut num" dir="auto">{[hit.duration ? clock(hit.duration) : null, hit.author].filter(Boolean).join(" · ")}</small>
      </div>
      <button class="btn icon bare" aria-label={t("editor.addNamed", { name: hit.title })} {@attach tip(t("editor.addTimeline"))} onclick={() => add(hit)}><Icon name="plus" /></button>
    </div>
  </li>
{/snippet}

<form onsubmit={(event) => (event.preventDefault(), (playing = null), finder.search())}>
  <label><Icon name={isLink(finder.query) ? "link" : "search"} size={16} /><input class="field" bind:this={field} bind:value={finder.query} placeholder={t("editor.searchOnline")} aria-label={t("editor.searchOnline")} spellcheck="false" onpaste={() => setTimeout(() => isLink(finder.query) && finder.search())} /></label>
  <Segments value={finder.video} label={t("discover.kind")} options={[{ value: false, label: t("discover.sound"), icon: "music" }, { value: true, label: t("discover.video"), icon: "recording" }]} onchange={setVideo} />
</form>

<div class="list">
  {#if !app.toolsReady}
    <div class="note">
      <p class="dim minor">{t("discover.toolsText")}</p>
      {#if tools}<Ticks value={tools.progress} label={t("job.tools")} alive />{:else}<button class="btn" onclick={() => attempt(call("install_tools"))}>{t("discover.getTools")}</button>{/if}
    </div>
  {/if}
  {#if finder.linkError}
    <div class="note"><p class="dim minor">{describe(finder.linkError)}</p><button class="btn" onclick={() => finder.search()}>{t("action.retry")}</button></div>
  {:else if finder.link}
    <ul>{#each finder.link.hits as hit (keyOf(hit))}{@render row(hit)}{/each}</ul>
  {:else if finder.asked}
    {#each shelves as shelf (shelf.source.id)}
      <h3>{shelf.source.name}</h3>
      <ul>{#each finder.only ? shelf.hits : shelf.hits.slice(0, FEW) as hit (keyOf(hit))}{@render row(hit)}{/each}</ul>
      {#if shelf.error}<p class="faint minor">{describe(shelf.error)}</p>
      {:else if !finder.only && shelf.hits.length > FEW}<button class="btn bare" onclick={() => (finder.only = shelf.source.id)}>{t("discover.allFrom", { name: shelf.source.name })}</button>
      {:else if finder.only && shelf.next !== null}<button class="btn" disabled={shelf.loading} onclick={() => finder.more(shelf.source.id)}>{t("discover.more")}</button>{/if}
    {:else}
      {#if !busy}<p class="dim minor">{t("editor.noneFound", { query: finder.asked })}</p>{/if}
    {/each}
    {#if finder.only}<button class="btn bare" onclick={() => (finder.only = null)}>{t("editor.allPlaces")}</button>{/if}
  {:else if !finder.resolving}
    <div class="start">
      <Icon name="link" size={26} />
      <p>{t("editor.onlineStart")}</p>
      <p class="faint minor">{t("editor.onlineText")}</p>
    </div>
  {/if}
  {#if busy}<div class="busy"><Ticks value={null} height={8} tone="text" /></div>{/if}
  {#if finder.asked || finder.link}<p class="faint minor rights">{t("discover.rights")}</p>{/if}
</div>

<style>
  form {
    flex: none;
    display: flex;
    gap: 8px;
    padding: 10px 12px 2px;
  }
  label {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  label :global(svg) {
    position: absolute;
    top: calc(50% - 8px);
    inset-inline-start: 10px;
    color: var(--faint);
    pointer-events: none;
  }
  label .field {
    padding-inline-start: 34px;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 8px 8px 16px;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  h3 {
    margin: 12px 6px 4px;
    color: var(--dim);
    font-size: 13.5px;
  }
  .hit {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 6px;
    border-radius: var(--r1);
    touch-action: none;
  }
  .hit:hover,
  .on {
    background: var(--raised);
  }
  .hit .btn {
    opacity: 0;
  }
  .hit:hover .btn,
  .hit .btn:focus-visible {
    opacity: 1;
  }
  .hit .btn:hover {
    background: var(--hover);
  }
  .picture {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 54px;
    height: 38px;
    border-radius: 6px;
    background: var(--hover);
    overflow: hidden;
  }
  .picture img,
  .picture video {
    position: absolute;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .sign {
    position: relative;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: rgb(8 9 10 / 0.66);
    color: #fff;
  }
  strong,
  small {
    display: block;
  }
  strong {
    font-size: 13.5px;
    font-weight: 600;
  }
  small {
    font-size: 12.5px;
  }
  .note {
    display: grid;
    gap: 10px;
    justify-items: start;
    margin: 6px 4px 12px;
    padding: 12px;
    border-radius: var(--r1);
    background: var(--card);
  }
  .start {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 34px 20px;
    color: var(--dim);
    text-align: center;
    text-wrap: balance;
  }
  .busy {
    padding: 12px 8px;
  }
  .rights {
    padding: 12px 6px 0;
  }
</style>
