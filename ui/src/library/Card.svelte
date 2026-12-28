<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import GameIcon from "../components/GameIcon.svelte";
  import CopyButton from "../share/CopyButton.svelte";
  import type { LibraryClip } from "../lib/api";
  import { address } from "../lib/bridge";
  import { KINDS } from "../lib/colours";
  import { restore } from "../lib/actions";
  import { bytes, clock, timeOfDay } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { pictureOf } from "../lib/pictures";
  import { app, updateClip } from "../lib/state.svelte";
  import { tintOf } from "../lib/tint.svelte";

  let {
    clip,
    height,
    wide,
    roomy,
    chosen,
    choosing,
    tabbable,
    first,
    onfocus,
    onclick,
    ontoggle,
    onpointerdown,
    oncontextmenu,
  }: {
    clip: LibraryClip;
    /** Of the picture. */
    height: number;
    /** Room for a word on the button. */
    wide: boolean;
    /** Room for the name of the game too. */
    roomy: boolean;
    chosen: boolean;
    /** Something is chosen, so a click chooses too. */
    choosing: boolean;
    tabbable: boolean;
    /** The tour points at this one. */
    first: boolean;
    onfocus: () => void;
    onclick: (event: MouseEvent) => void;
    ontoggle: () => void;
    onpointerdown: (event: PointerEvent) => void;
    oncontextmenu: (event: MouseEvent) => void;
  } = $props();

  const PICTURES = 24;
  const REST = 260;
  const moving = $derived(clip.kind !== "screenshot");

  // Moving over the picture looks through the clip, and resting plays it from there.
  let share = $state<number | null>(null);
  let playing = $state(false);
  let ready = $state(false);
  let video = $state<HTMLVideoElement | null>(null);
  let rest: ReturnType<typeof setTimeout> | undefined;
  let last = -1;

  function move(event: PointerEvent) {
    if (!moving || event.pointerType === "touch" || event.buttons) return;
    // The browser repeats a move when something changes under a resting pointer.
    if (event.clientX === last) return;
    last = event.clientX;
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    share = Math.min(0.999, Math.max(0, (event.clientX - box.left) / box.width));
    playing = false;
    ready = false;
    clearTimeout(rest);
    rest = setTimeout(() => (playing = true), REST);
  }

  function leave() {
    clearTimeout(rest);
    last = -1;
    share = null;
    playing = false;
    ready = false;
  }

  $effect(() => {
    if (!video || !playing || share === null) return;
    video.currentTime = share * clip.duration;
    video.play().catch(() => {});
  });

  const picture = $derived(share === null ? 0 : Math.floor(share * PICTURES));
  let at = $state(0);
  const head = $derived(playing && ready && clip.duration ? at / clip.duration : (share ?? 0));
  /** Clips are what is expected here, so only the others carry a sign. */
  const kind = $derived(clip.kind === "replay" ? null : KINDS[clip.kind]);
  const game = $derived(clip.game ? app.gameById.get(clip.game)?.name : undefined);
</script>

<!-- The keyboard is handled for the whole grid. -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class={["card", { chosen, choosing }]}
  role="gridcell"
  data-clip={clip.id}
  data-tour={first ? "clip" : undefined}
  tabindex={tabbable ? 0 : -1}
  aria-selected={chosen}
  aria-label="{clip.title}, {game ?? t('clip.screen')}, {t(`kind.${clip.kind}`)}{moving ? `, ${clock(clip.duration)}` : ''}"
  {onfocus}
  {onclick}
  {onpointerdown}
  {oncontextmenu}
>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="picture" style={tintOf(clip.game)} style:height="{height}px" onpointermove={move} onpointerleave={leave}>
    <img src={pictureOf(clip)} alt="" loading="lazy" decoding="async" draggable="false" />
    {#if share !== null}
      <div class="strip" style:width="{PICTURES * 100}%" style:transform="translateX({-(picture / PICTURES) * 100}%)" style:background-image="url({address(`strip/clip:${clip.id}?count=${PICTURES}&height=180`)})"></div>
      {#if playing}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video bind:this={video} class={{ ready }} src={address(`clip/${clip.id}`)} muted loop playsinline preload="auto" onplaying={() => (ready = true)} ontimeupdate={(event) => (at = event.currentTarget.currentTime)}></video>
      {/if}
      <i class="head" style:transform="scaleX({head})"></i>
    {/if}

    <button class="check" tabindex="-1" aria-label={t("select.one")} onclick={(event) => (event.stopPropagation(), ontoggle())}><span>{#if chosen}<Icon name="check" size={14} />{/if}</span></button>
    {#if clip.trashed === null}
      <button class={["star on-picture", { on: clip.favorite }]} tabindex="-1" aria-label={clip.favorite ? t("clip.unfavorite") : t("clip.favorite")} aria-pressed={clip.favorite} onclick={(event) => (event.stopPropagation(), updateClip(clip.id, { favorite: !clip.favorite }))}><Icon name={clip.favorite ? "starFull" : "star"} size={17} /></button>
    {/if}
    <span class="facts num on-picture" dir="ltr">
      {#if clip.markers.length}<span><b style:color="var(--marker)"><Icon name="marker" size={12} /></b>{clip.markers.length}</span>{/if}
      <span>{#if kind}<b style:color="var({kind.colour})"><Icon name={kind.icon} size={14} /></b>{/if}{#if moving}{share !== null ? clock(head * clip.duration) + " / " : ""}{clock(clip.duration)}{/if}</span>
    </span>
  </div>
  <div class="below">
    <strong class="cut" dir="auto">{clip.title}</strong>
    <div class="line">
      <span class="about minor grow"><GameIcon id={clip.game} size={15} /><span class="cut">{[roomy ? (game ?? t("clip.screen")) : null, timeOfDay(clip.created), bytes(clip.bytes)].filter(Boolean).join(" · ")}</span></span>
      {#if clip.trashed === null}<CopyButton {clip} {wide} tour={first} />
      {:else}<button class="btn back" tabindex="-1" onclick={(event) => (event.stopPropagation(), restore([clip.id]))} onpointerdown={(event) => event.stopPropagation()}><Icon name="reset" size={16} />{t("clip.restore")}</button>{/if}
    </div>
  </div>
</div>

<style>
  .card {
    position: relative;
    min-width: 0;
    border-radius: var(--r2);
    background: var(--card);
    outline-offset: 3px;
    transition: background var(--quick);
  }
  .card:hover {
    background: color-mix(in srgb, var(--card), var(--raised) 55%);
  }
  :global([data-theme="light"]) .card {
    box-shadow: 0 0 0 1px var(--line);
  }
  .picture {
    position: relative;
    overflow: hidden;
    border-start-start-radius: var(--r2);
    border-start-end-radius: var(--r2);
    /* Until the picture is there. */
    background: color-mix(in srgb, var(--tint, var(--raised)) 16%, var(--card));
    /* Without this, corners let the video through while it starts. */
    isolation: isolate;
  }
  img,
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  video {
    opacity: 0;
  }
  video.ready {
    opacity: 1;
  }
  .strip {
    position: absolute;
    inset-block: 0;
    left: 0;
    background-size: 100% 100%;
  }
  .head {
    position: absolute;
    inset: auto 0 0;
    height: 3px;
    background: var(--accent);
    transform-origin: left;
  }
  .chosen {
    background: var(--accent-soft);
  }
  .chosen::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 3px var(--accent);
    pointer-events: none;
  }
  .facts {
    position: absolute;
    inset-inline-end: 8px;
    bottom: 9px;
    display: flex;
    gap: 4px;
    pointer-events: none;
  }
  .facts b {
    display: flex;
  }
  .facts > span {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 21px;
    padding: 0 6px;
    border-radius: calc(var(--round) * 8px);
    background: rgb(8 9 10 / 0.78);
    color: #fff;
    font-size: 12.5px;
    font-weight: 620;
  }
  .check,
  .star {
    position: absolute;
    top: 0;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    color: #fff;
    opacity: 0;
    transition: opacity var(--quick);
  }
  .check {
    inset-inline-start: 0;
  }
  .star {
    inset-inline-end: 0;
    filter: drop-shadow(0 0 2px rgb(0 0 0 / 0.9));
  }
  .star.on {
    color: var(--star);
  }
  .check span {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: calc(var(--round) * 8px);
    background: rgb(8 9 10 / 0.55);
    box-shadow: inset 0 0 0 2px #fff;
  }
  .chosen .check span {
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: none;
  }
  .card:hover .check,
  .card:hover .star,
  .card:focus-visible .check,
  .choosing .check,
  .star.on {
    opacity: 1;
  }
  .below {
    height: 74px;
    padding: 10px 9px 0 12px;
  }
  strong {
    display: block;
    font-weight: 620;
    line-height: 1.3;
  }
  .line,
  .about {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .line {
    height: 32px;
    margin-top: 2px;
  }
  .about {
    color: var(--dim);
  }
  .back {
    height: 30px;
    padding: 0 10px 0 8px;
    font-size: 13px;
  }
</style>
