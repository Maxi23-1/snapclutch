<script lang="ts">
  import { onMount } from "svelte";
  import Empty from "../components/Empty.svelte";
  import Icon from "../components/Icon.svelte";
  import Segments from "../components/Segments.svelte";
  import Ticks from "../components/Ticks.svelte";
  import HitRow from "../discover/HitRow.svelte";
  import { sourceColour } from "../discover/sources";
  import type { Hit } from "../lib/api";
  import { address, call } from "../lib/bridge";
  import { finder, isLink } from "../lib/finder.svelte";
  import { listOf } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { app, attempt, describe } from "../lib/state.svelte";

  onMount(() => void attempt(finder.open()));

  const shown = $derived(finder.shelves.filter((shelf) => !finder.only || shelf.source.id === finder.only));
  const busy = $derived(finder.resolving || shown.some((shelf) => shelf.loading));
  const empty = $derived(finder.asked && !busy && shown.every((shelf) => !shelf.hits.length && !shelf.error));
  const link = $derived(isLink(finder.query));
  const tools = $derived(app.jobs.find((job) => job.kind === "tools" && job.state === "running"));

  // One thing plays at a time.
  let playing = $state.raw<{ key: string; hit: Hit; video: boolean; url: string | null } | null>(null);
  const keyOf = (hit: Hit) => `${hit.source} ${hit.id}`;

  async function play(hit: Hit) {
    const key = keyOf(hit);
    if (playing?.key === key) return void (playing = null);
    // A pasted link may lead anywhere, so the window does not load it by itself.
    const direct = finder.video || hit.source === "link" ? null : hit.audioUrl;
    playing = { key, hit, video: finder.video, url: direct };
    if (direct) return;
    const found = await attempt(call("preview", { hit, video: finder.video }));
    if (playing?.key !== key) return;
    playing = found ? { ...playing, url: address(found) } : null;
  }

  function setVideo(video: boolean) {
    finder.video = video;
    finder.only = null;
    playing = null;
    if (finder.asked) finder.search();
  }
</script>

{#snippet list(hits: Hit[])}
  <ul class={{ videos: finder.video }}>
    {#each hits as hit (keyOf(hit))}<HitRow {hit} video={finder.video} playing={playing?.key === keyOf(hit) ? playing : null} onplay={() => play(hit)} onended={() => (playing = null)} />{/each}
  </ul>
{/snippet}

<section>
  <div class="page">
    <form onsubmit={(event) => (event.preventDefault(), (playing = null), finder.search())} data-tour="discover.find">
      <Icon name={link ? "link" : "search"} size={20} />
      <!-- svelte-ignore a11y_autofocus -->
      <input autofocus bind:value={finder.query} placeholder={t("discover.placeholder")} aria-label={t("discover.placeholder")} spellcheck="false" />
      {#if finder.query}<button type="button" class="btn icon bare" aria-label={t("discover.clear")} onclick={() => finder.clear()}><Icon name="close" /></button>{/if}
      <button class="btn main" disabled={!finder.query.trim()}>{link ? t("discover.open") : t("discover.search")}</button>
    </form>

    <div class="choices">
      <Segments value={finder.video} label={t("discover.kind")} options={[{ value: false, label: t("discover.sound") }, { value: true, label: t("discover.video") }]} onchange={setVideo} />
      {#if finder.shelves.length > 1}
        <div class="places" role="group" aria-label={t("discover.sources")}>
          <button aria-pressed={finder.only === null} onclick={() => (finder.only = null)}>{t("discover.all")}</button>
          {#each finder.shelves as { source } (source.id)}<button style:--tint={sourceColour(source.id)} aria-pressed={finder.only === source.id} onclick={() => (finder.only = source.id)}><i class="dot"></i>{source.name}</button>{/each}
        </div>
      {/if}
      {#if busy}<div class="busy"><Ticks value={null} height={8} /></div>{/if}
    </div>

    {#if !app.toolsReady}
      <div class="tools">
        <span class="tile"><Icon name="import" size={22} /></span>
        <div class="grow"><h2>{t("discover.tools")}</h2><p class="dim">{t("discover.toolsText")}</p>{#if tools}<Ticks value={tools.progress} label={t("job.tools")} alive />{/if}</div>
        {#if !tools}<button class="btn" onclick={() => attempt(call("install_tools"))}>{t("discover.getTools")}</button>{/if}
      </div>
    {/if}

    {#if finder.linkError}
      <Empty icon="warning" title={describe(finder.linkError)}><button class="btn" onclick={() => finder.search()}>{t("action.retry")}</button></Empty>
    {:else if finder.link}
      {#if finder.link.hits.length > 1}<h2 class="shelf" dir="auto">{finder.link.title}</h2>{/if}
      {@render list(finder.link.hits)}
    {:else if empty}
      <Empty icon="search" title={t("discover.nothing", { query: finder.asked })} text={t("discover.nothingText")} />
    {:else if finder.asked}
      {#each shown as shelf (shelf.source.id)}
        {#if shelf.hits.length || shelf.error || shelf.loading}
          <div class="shelf" style:--tint={sourceColour(shelf.source.id)}><i class="dot"></i><h2>{shelf.source.name}</h2></div>
          {@render list(finder.only ? shelf.hits : shelf.hits.slice(0, finder.video ? 4 : 5))}
          {#if shelf.error}
            <p class="trouble dim"><Icon name="warning" size={16} /><span>{describe(shelf.error)}</span><button class="btn bare" onclick={() => finder.more(shelf.source.id)}>{t("action.retry")}</button></p>
          {:else if shelf.loading && !shelf.hits.length}
            <div class="ghosts" aria-hidden="true">{#each [0, 1, 2] as row (row)}<i></i>{/each}</div>
          {:else if !finder.only && shelf.hits.length > (finder.video ? 4 : 5)}
            <button class="btn bare all" onclick={() => (finder.only = shelf.source.id)}>{t("discover.allFrom", { name: shelf.source.name })}</button>
          {:else if finder.only && shelf.next !== null}
            <button class="btn" disabled={shelf.loading} onclick={() => finder.more(shelf.source.id)}>{t("discover.more")}</button>
          {/if}
        {/if}
      {/each}
    {:else if !finder.resolving}
      <Empty icon="discover" title={t("discover.start")} text={t("discover.startText", { list: listOf(finder.linkOnly.map((source) => source.name)) })}>
        {#each finder.searchable as source (source.id)}<span class="from" style:--tint={sourceColour(source.id)}><i class="dot"></i>{source.name}</span>{/each}
      </Empty>
    {/if}

    {#if finder.asked || finder.link}<p class="faint minor rights">{t("discover.rights")}</p>{/if}
  </div>
</section>

<style>
  section {
    flex: 1;
    min-width: 0;
    background: var(--stage);
    border-start-start-radius: var(--r3);
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .page {
    max-width: 920px;
    min-height: 100%;
    margin: 0 auto;
    padding: 28px 28px 40px;
  }
  form {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 52px;
    padding-inline: 16px 9px;
    border-radius: var(--r2);
    background: var(--card);
    color: var(--dim);
  }
  form:focus-within {
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: none;
    outline: none;
    color: var(--text);
    font-size: 15px;
    user-select: text;
    -webkit-user-select: text;
  }
  input::placeholder {
    color: var(--faint);
    opacity: 1;
  }
  .choices {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 16px;
    min-height: var(--control);
    margin-top: 14px;
  }
  .places {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--tint);
  }
  .from {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 12px;
    border-radius: var(--r1);
    background: color-mix(in srgb, var(--tint) 13%, var(--card));
    font-weight: 550;
  }
  .places button {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    padding: 0 11px;
    border-radius: var(--r1);
    color: var(--dim);
    font-weight: 550;
  }
  .places button:hover {
    color: var(--text);
  }
  .places [aria-pressed="true"] {
    background: color-mix(in srgb, var(--tint, var(--accent)) 18%, var(--stage));
    color: var(--text);
  }
  .busy {
    width: 90px;
    margin-inline-start: auto;
  }
  .shelf {
    display: flex;
    align-items: center;
    gap: 9px;
    margin: 28px 0 8px;
  }
  .shelf .dot {
    width: 10px;
    height: 10px;
  }
  .videos {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 18px 16px;
  }
  .tools {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px 18px;
    margin-top: 18px;
    padding: 18px 20px;
    border-radius: var(--r2);
    background: var(--card);
  }
  .tools .grow {
    display: grid;
    gap: 5px;
    flex-basis: 240px;
  }
  .trouble {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px;
  }
  .ghosts {
    display: grid;
    gap: 6px;
  }
  .ghosts i {
    height: 52px;
    border-radius: var(--r1);
    background: var(--card);
    opacity: 0.6;
  }
  .all {
    margin: 8px 0 0;
    margin-inline-start: -13px;
  }
  .rights {
    margin-top: 28px;
  }
</style>
