<script lang="ts">
  // Finds pictures on the internet. Who made them and what may be done with them stands next to each one.
  import Icon from "../../components/Icon.svelte";
  import Ticks from "../../components/Ticks.svelte";
  import type { AppError, ImageHit } from "../../lib/api";
  import { call } from "../../lib/bridge";
  import { isLink } from "../../lib/finder.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { openContextMenu } from "../../lib/menu.svelte";
  import { attempt, describe } from "../../lib/state.svelte";
  import { tip } from "../../lib/tip.svelte";
  import type { Point } from "../sheet";
  import { studio } from "../studio.svelte";
  import { byKey, carry } from "./carry";
  import { found } from "./found.svelte";

  let field = $state<HTMLInputElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let broken = $state.raw(new Set<string>());
  $effect(() => {
    if (studio.asked !== "online" || !field) return;
    studio.asked = null;
    field.focus();
    field.select();
  });

  const keyOf = (hit: ImageHit) => `${hit.source} ${hit.id}`;
  async function search() {
    const query = found.query.trim();
    if (isLink(query)) {
      await studio.addFrom({ type: "url", url: query.startsWith("www.") ? `https://${query}` : query });
      return;
    }
    await found.search();
  }
  const add = (hit: ImageHit, at?: Point) => void studio.addHit(hit, at);
  /** Two columns, each new one into the shorter, so that all keep their shape. */
  const columns = $derived.by(() => {
    const [sides, heights]: [ImageHit[][], number[]] = [[[], []], [0, 0]];
    for (const hit of found.hits) {
      const side = heights[0] <= heights[1] ? 0 : 1;
      sides[side].push(hit);
      heights[side] += Math.min(2, Math.max(0.4, (hit.height || 3) / (hit.width || 4))) + 0.32;
    }
    return sides;
  });
  function onscroll() {
    if (list && list.scrollTop + list.clientHeight > list.scrollHeight - 500) void found.more();
  }
</script>

<form onsubmit={(event) => (event.preventDefault(), void search())}>
  <label><Icon name={isLink(found.query) ? "link" : "search"} size={16} /><input class="field" bind:this={field} bind:value={found.query} placeholder={t("image.searchOnline")} aria-label={t("image.searchOnline")} spellcheck="false" onpaste={() => setTimeout(() => isLink(found.query) && void search())} onkeydown={(event) => event.key === "Escape" && (event.stopPropagation(), event.currentTarget.blur())} /></label>
</form>
<div class="list" bind:this={list} {onscroll}>
  {#if found.hits.length}
    <div class="columns">
      {#each columns as hits, side (side)}
        <ul>
          {#each hits as hit (keyOf(hit))}
            <li>
              <button
                class="picture"
                aria-label={t("editor.addNamed", { name: hit.title })}
                style:aspect-ratio={Math.min(2.5, Math.max(0.5, (hit.width || 4) / (hit.height || 3)))}
                {@attach tip(`${hit.title} · ${hit.width} × ${hit.height}`)}
                onpointerdown={(event) => carry(event, { picture: hit.thumbnail, title: hit.title }, (at) => add(hit, at))}
                onkeydown={(event) => byKey(event, () => add(hit))}
                oncontextmenu={(event) => openContextMenu(event, () => [{ label: t("action.add"), icon: "plus", run: () => add(hit) }, { label: t("discover.website"), icon: "external", run: () => void attempt(call("open_link", { url: hit.pageUrl })) }])}
              >
                {#if broken.has(keyOf(hit))}<Icon name="image" size={22} />{:else}<img src={hit.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => (broken = new Set([...broken, keyOf(hit)]))} />{/if}
              </button>
              <button class="credit" {@attach tip(t("discover.website"))} onclick={() => void attempt(call("open_link", { url: hit.pageUrl }))}><span class="cut" dir="auto">{hit.author ?? hit.source}</span><span class="cut faint">{[hit.license, hit.author ? hit.source : null].filter(Boolean).join(" · ") || t("image.noLicense")}</span></button>
            </li>
          {/each}
        </ul>
      {/each}
    </div>
  {:else if found.error}
    <div class="note"><p class="dim minor">{describe(found.error as AppError)}</p><button class="btn" onclick={() => void search()}>{t("action.retry")}</button></div>
  {:else if found.asked && !found.loading}
    <p class="dim minor">{t("editor.noneFound", { query: found.asked })}</p>
  {:else if !found.loading}
    <div class="start"><Icon name="image" size={28} /><p>{t("image.onlineStart")}</p><p class="faint minor">{t("image.onlineText")}</p></div>
  {/if}
  {#if found.loading || studio.loading}<div class="busy"><Ticks value={null} height={8} tone="text" label={t("image.loading")} /></div>{/if}
  {#if found.hits.length}<p class="faint minor rights">{t("image.rights")}</p>{/if}
</div>

<style>
  form {
    flex: none;
    padding: 10px 12px 4px;
  }
  label {
    position: relative;
    display: block;
  }
  label :global(svg) {
    position: absolute;
    top: calc(50% - 8px);
    inset-inline-start: 10px;
    color: var(--faint);
    pointer-events: none;
  }
  .field {
    padding-inline-start: 34px;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 6px 6px 16px 12px;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }
  .columns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  ul {
    display: grid;
    align-content: start;
    gap: 8px;
    min-width: 0;
  }
  .picture {
    display: grid;
    place-items: center;
    width: 100%;
    border-radius: var(--r1);
    background: var(--raised);
    color: var(--faint);
    overflow: hidden;
    touch-action: none;
  }
  .picture:hover {
    box-shadow: 0 0 0 2px var(--accent-line);
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .credit {
    display: grid;
    width: 100%;
    padding: 4px 2px 0;
    font-size: 12px;
    line-height: 1.35;
    color: var(--dim);
  }
  .credit:hover {
    color: var(--text);
  }
  .start {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 40px 18px;
    color: var(--dim);
    text-align: center;
    text-wrap: balance;
  }
  .note {
    display: grid;
    justify-items: start;
    gap: 10px;
    padding: 8px 0;
  }
  .busy {
    padding: 14px 4px;
  }
  .rights {
    padding: 12px 2px 0;
  }
</style>
