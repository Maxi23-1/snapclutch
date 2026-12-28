<script lang="ts">
  // Marked moments with a picture of each: a click goes there, the name can be changed in place.
  import type { Marker } from "../lib/api";
  import { MARKS, markColour } from "../lib/colours";
  import { clock } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { openContextMenu, openMenu, type MenuItem } from "../lib/menu.svelte";
  import { tip } from "../lib/tip.svelte";
  import Icon from "./Icon.svelte";
  import Moment from "./Moment.svelte";

  let {
    markers,
    now,
    picture,
    clipLabel,
    onjump,
    onchange,
    onclip,
  }: {
    markers: Marker[];
    now: number;
    /** Where the picture of a moment comes from. */
    picture: (at: number) => { src: string; at: number } | null;
    /** What `onclip` does. */
    clipLabel: string;
    onjump: (at: number) => void;
    onchange: (markers: Marker[]) => void;
    /** Makes something of the seconds around a moment. */
    onclip: (marker: Marker) => void;
  } = $props();

  const sorted = $derived(markers.toSorted((a, b) => a.at - b.at));
  /** The last one that was passed. */
  const current = $derived(sorted.findLast((marker) => marker.at <= now + 0.05));
  let list = $state<HTMLElement | null>(null);

  const change = (marker: Marker, what: Partial<Marker>) => onchange(markers.map((one) => (one === marker ? { ...one, ...what } : one)));
  const items = (marker: Marker): MenuItem[] => [
    { label: clipLabel, icon: "scissors", run: () => onclip(marker) },
    ...MARKS.map((colour, index) => ({ label: t(`mark.color.${index as 0}`), icon: "marker" as const, colour, checked: (marker.color ?? 0) === index, divided: index === 0, run: () => change(marker, { color: index }) })),
    { label: t("action.remove"), icon: "trash", danger: true, divided: true, run: () => onchange(markers.filter((one) => one !== marker)) },
  ];
  $effect(() => {
    if (current) list?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" });
  });
</script>

<ul bind:this={list}>
  {#each sorted as marker (marker.at)}
    {const from = $derived(picture(marker.at))}
    {const time = $derived(clock(marker.at))}
    <li style:--mark="var({markColour(marker)})" aria-current={marker === current} oncontextmenu={(event) => openContextMenu(event, () => items(marker))}>
      <button class="picture" aria-label={t("player.goTo", { time })} onclick={() => onjump(marker.at)}>
        {#if from}{#key `${from.src} ${from.at}`}<Moment src={from.src} at={from.at} />{/key}{:else}<Icon name="marker" size={16} />{/if}
      </button>
      <div class="words">
        <input value={marker.label} placeholder={t("player.marker")} aria-label={t("player.markerAt", { time })} maxlength="80" dir="auto" spellcheck="false" onchange={(event) => change(marker, { label: event.currentTarget.value.trim() })} onkeydown={(event) => (event.key === "Enter" || event.key === "Escape") && (event.stopPropagation(), event.currentTarget.blur())} />
        <button class="num" onclick={() => onjump(marker.at)}>{time}</button>
      </div>
      <button class="btn icon bare" aria-label="{clipLabel}: {time}" {@attach tip(clipLabel)} onclick={() => onclip(marker)}><Icon name="scissors" size={16} /></button>
      <button class="btn icon bare" aria-label="{t('action.more')}: {time}" onclick={(event) => openMenu(event, () => items(marker), { end: true })}><Icon name="more" size={16} /></button>
    </li>
  {/each}
</ul>

<style>
  ul {
    display: grid;
    gap: 2px;
    margin-inline: -8px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 5px 2px 5px 8px;
    border-radius: var(--r1);
  }
  li:hover,
  li:focus-within {
    background: var(--card);
  }
  [aria-current="true"] {
    background: color-mix(in srgb, var(--mark) 13%, transparent);
  }
  .picture {
    display: grid;
    place-items: center;
    flex: none;
    width: 76px;
    height: 43px;
    margin-inline-end: 7px;
    border-radius: 5px;
    background: var(--raised);
    color: var(--mark);
    box-shadow: 0 0 0 2px var(--mark);
    overflow: hidden;
  }
  .words {
    flex: 1;
    display: grid;
    justify-items: start;
    min-width: 0;
  }
  .num {
    padding: 0 5px;
    color: var(--mark);
    font-size: 12.5px;
    font-weight: 620;
    line-height: 1.4;
  }
  input {
    width: 100%;
    height: 24px;
    padding: 0 5px;
    border: 0;
    border-radius: 5px;
    background: none;
    font-weight: 550;
    text-overflow: ellipsis;
    user-select: text;
    -webkit-user-select: text;
  }
  input:hover {
    background: var(--raised);
  }
  input:focus {
    background: var(--raised);
    outline: 2px solid var(--accent-line);
    outline-offset: -2px;
  }
  input::placeholder {
    color: var(--dim);
    opacity: 1;
  }
  .btn {
    width: 28px;
    opacity: 0;
  }
  li:hover .btn,
  li:focus-within .btn {
    opacity: 1;
  }
</style>
