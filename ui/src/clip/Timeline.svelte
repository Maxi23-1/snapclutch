<script lang="ts">
  // The clip from left to right: times, pictures with the two handles, and every sound with its volume.
  import { untrack } from "svelte";
  import Icon from "../components/Icon.svelte";
  import Slider from "../components/Slider.svelte";
  import Wave from "../components/Wave.svelte";
  import { address } from "../lib/bridge";
  import { markColour, TRACKS } from "../lib/colours";
  import { clock, fine, percent, span } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { rulerStep, rulerTimes } from "../lib/ruler";
  import { tip } from "../lib/tip.svelte";
  import type { Player } from "./player.svelte";

  let { player, zoom = $bindable(1) }: { player: Player; zoom: number } = $props();

  const STRIP = 54;
  const PICTURE = (STRIP * 16) / 9;
  const clip = $derived(player.clip);
  const duration = $derived(Math.max(0.01, clip.duration));

  /** Room for the handles, which reach over the ends. */
  const PAD = 8;
  let full = $state(0);
  const view = $derived(Math.max(0, full - PAD * 2));
  let left = $state(0);
  let lanes = $state<HTMLElement | null>(null);
  const width = $derived(view * zoom);
  const perSecond = $derived(width / duration);
  const shown = $derived({ from: left / Math.max(1, width), to: (left + view) / Math.max(1, width) });
  const step = $derived(rulerStep(perSecond || 1));
  const times = $derived(view ? rulerTimes(shown.from * duration, shown.to * duration, step) : []);
  /** Enough for what is in view, in two steps so that zooming does not ask again and again. There are never more than 60. */
  const pictures = $derived(Math.min(60, Math.max(1, zoom > 3 ? 60 : Math.ceil(view / PICTURE / 12) * 12)));
  const strip = $derived(address(`strip/clip:${clip.id}?count=${pictures}&height=${STRIP * 2}`));
  const cells = $derived.by(() => {
    const [first, last] = [Math.floor(left / PICTURE), Math.ceil((left + view) / PICTURE)];
    return Array.from({ length: Math.max(0, Math.min(last, Math.ceil(width / PICTURE)) - first) }, (_, at) => {
      const cell = first + at;
      return { cell, picture: Math.min(pictures - 1, Math.floor((((cell + 0.5) * PICTURE) / width) * pictures)) };
    });
  });

  const PIECES = 3000;
  let peaks = $state.raw<(Int16Array | null)[]>([]);
  $effect(() => {
    const { id, tracks } = clip;
    let gone = false;
    untrack(() => (peaks = tracks.map(() => null)));
    tracks.forEach(async ({ index }, at) => {
      try {
        const answer = await fetch(address(`wave/clip:${id}.${index}?count=${PIECES}`));
        const bytes = await answer.arrayBuffer();
        if (answer.ok && !gone) peaks = peaks.with(at, new Int16Array(bytes));
      } catch {
        // The sound still plays, it just has no picture.
      }
    });
    return () => (gone = true);
  });

  const timeAt = (x: number) => ((x - lanes!.getBoundingClientRect().left - PAD + left) / width) * duration;

  /** Follows the pointer until it is let go. */
  function follow(event: PointerEvent, act: (at: number) => void) {
    if (event.button !== 0) return;
    event.stopPropagation();
    const node = event.currentTarget as HTMLElement;
    node.setPointerCapture(event.pointerId);
    const move = (event: PointerEvent) => act(timeAt(event.clientX));
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", () => node.removeEventListener("pointermove", move), { once: true });
    act(timeAt(event.clientX));
  }

  function grab(event: PointerEvent, which: "from" | "to") {
    player.pause();
    // The handle keeps its distance to the pointer.
    const off = player[which] - timeAt(event.clientX);
    follow(event, (at) => {
      if (which === "from") player.setFrom(snap(at + off));
      else player.setTo(snap(at + off));
      player.seek(player[which]);
    });
  }

  /** The playhead and the markers pull a little. */
  function snap(at: number): number {
    const near = 6 / perSecond;
    return [...clip.markers.map((marker) => marker.at), 0, duration].find((place) => Math.abs(place - at) < near) ?? at;
  }

  function nudge(event: KeyboardEvent, which: "from" | "to") {
    const way = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!way) return;
    event.preventDefault();
    event.stopPropagation();
    const by = event.shiftKey ? 1 : 1 / (clip.fps || 30);
    if (which === "from") player.setFrom(player.from + way * by);
    else player.setTo(player.to + way * by);
    player.pause();
    player.seek(player[which]);
  }

  /** Keeps the time under the pointer, or under the playhead, where it is. */
  export function zoomTo(next: number, at = player.time) {
    const most = Math.max(1, (duration * 160) / Math.max(1, view));
    const x = (at / duration) * width - left;
    zoom = Math.min(most, Math.max(1, next));
    const moved = (at / duration) * view * zoom - x;
    // The new width has to be there first.
    requestAnimationFrame(() => lanes && (lanes.scrollLeft = moved));
  }

  function onwheel(event: WheelEvent) {
    if (event.ctrlKey || event.metaKey) {
      event.preventDefault();
      zoomTo(zoom * Math.exp(-event.deltaY * 0.0022), timeAt(event.clientX));
    } else if (zoom > 1 && lanes && !event.shiftKey && Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
      event.preventDefault();
      lanes.scrollLeft += event.deltaY;
    }
  }

  // When zoomed in, the view turns the page as the playhead leaves it.
  $effect(() => {
    if (!player.playing || zoom <= 1 || !lanes) return;
    const x = (player.time / duration) * width;
    const seen = untrack(() => left);
    if (x > seen + view - 8 || x < seen) lanes.scrollLeft = x - 40;
  });

  const place = (at: number) => `translateX(${(at / duration) * width}px)`;
</script>

<div class="timeline" dir="ltr">
  <div class="heads">
    <div class="time num"><strong>{fine(player.time)}</strong><span class="faint">{player.cut ? t("player.selected", { length: fine(player.length) }) : fine(duration)}</span></div>
    {#each clip.tracks as track, at (track.index)}
      {const name = $derived(track.name || t(`track.${track.role ?? "other"}`))}
      {const sign = $derived(track.role ? TRACKS[track.role] : undefined)}
      <div class="head" style:--sign={sign && `var(${sign.colour})`}>
        <button class={["btn icon bare", { off: player.volumes[at] === 0 }]} aria-label={player.volumes[at] ? `${t("player.mute")}: ${name}` : `${t("player.unmute")}: ${name}`} {@attach tip(name)} onclick={() => (player.volumes[at] = player.volumes[at] ? 0 : 1)}>
          <Icon name={player.volumes[at] === 0 ? "speakerOff" : (sign?.icon ?? "speaker")} size={16} />
        </button>
        <Slider value={player.volumes[at]} colour={sign?.colour} max={2} step={0.05} reset={1} label={t("sound.volume", { name })} text={percent(player.volumes[at])} oninput={(volume) => (player.volumes[at] = volume)} />
        <span class="num faint">{percent(player.volumes[at])}</span>
      </div>
    {/each}
  </div>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="lanes" bind:this={lanes} bind:clientWidth={full} onscroll={(event) => (left = event.currentTarget.scrollLeft)} {onwheel} onpointerdown={(event) => follow(event, (at) => player.seek(at))}>
    <div class="content" style:width="{width}px">
      <div class="ruler" style:background-size="{(step * perSecond) / 5}px 5px">
        {#each times as time (time)}
          <span class="num" style:transform={place(time)}>{(duration - time) * perSecond < 34 ? "" : step < 1 ? time.toFixed(1) : clock(time)}</span>
        {/each}
      </div>
      <div class="strip">
        {#each cells as { cell, picture } (cell)}
          <i style:transform="translateX({cell * PICTURE}px)" style:width="{PICTURE}px" style:background-image="url({strip})" style:background-size="{pictures * 100}% 100%" style:background-position="{pictures > 1 ? (picture / (pictures - 1)) * 100 : 0}% 0"></i>
        {/each}
      </div>
      {#each clip.tracks as track, at (track.index)}
        <div class={["wave", { off: player.volumes[at] === 0 }]}>
          <div style:width="{view}px" style:transform="translateX({left}px)"><Wave peaks={peaks[at] ?? null} from={shown.from} to={shown.to} scale={player.volumes[at]} colour={track.role ? TRACKS[track.role].colour : undefined} /></div>
        </div>
      {/each}

      <div class="out" style:width="{player.from * perSecond}px"></div>
      <div class="out" style:left="{player.to * perSecond}px" style:right="0"></div>
      <div class={["frame", { cut: player.cut }]} style:left="{player.from * perSecond}px" style:width="{Math.max(0, player.to - player.from) * perSecond}px">
        <div class="handle" role="slider" tabindex="0" aria-label={t("player.start")} aria-valuenow={player.from} aria-valuemin={0} aria-valuemax={player.to} aria-valuetext={span(player.from)} onpointerdown={(event) => grab(event, "from")} onkeydown={(event) => nudge(event, "from")}></div>
        <div class="handle end" role="slider" tabindex="0" aria-label={t("player.end")} aria-valuenow={player.to} aria-valuemin={player.from} aria-valuemax={duration} aria-valuetext={span(player.to)} onpointerdown={(event) => grab(event, "to")} onkeydown={(event) => nudge(event, "to")}></div>
      </div>

      {#each clip.markers as marker (marker.at)}
        <button class="marker" style:--mark="var({markColour(marker)})" style:transform={place(marker.at)} aria-label={marker.label || t("player.markerAt", { time: clock(marker.at) })} {@attach tip(marker.label || t("player.markerAt", { time: clock(marker.at) }))} onpointerdown={(event) => event.stopPropagation()} onclick={() => player.seek(marker.at)}></button>
      {/each}
      <div class="playhead" style:transform={place(player.time)}><b></b></div>
    </div>
  </div>
</div>

<style>
  .timeline {
    --lane: 28px;
    display: grid;
    grid-template-columns: 176px minmax(0, 1fr);
    gap: 14px;
    padding: 0 18px 10px;
  }
  .heads {
    min-width: 0;
  }
  .time {
    display: grid;
    align-content: center;
    height: 84px;
    line-height: 1.25;
  }
  .time strong {
    font-size: 20px;
    font-weight: 650;
    letter-spacing: -0.02em;
  }
  .time span {
    font-size: 12.5px;
  }
  .head {
    display: grid;
    grid-template-columns: 26px 1fr 40px;
    align-items: center;
    gap: 6px;
    height: var(--lane);
    --slider-ground: var(--chrome);
  }
  .head .btn {
    color: var(--sign, var(--dim));
    width: 26px;
    height: 24px;
    margin-inline-start: -4px;
  }
  .head span {
    font-size: 12px;
    text-align: end;
  }
  .off {
    opacity: 0.45;
  }
  .lanes {
    position: relative;
    overflow: auto hidden;
    margin: 0 -8px;
    padding: 0 8px;
  }
  .content {
    position: relative;
    padding-bottom: 4px;
  }
  .ruler {
    position: relative;
    height: 24px;
    background: linear-gradient(to right, var(--edge) 0 1px, transparent 1px) 0 100% / 20px 5px repeat-x;
    background-size: 20px 5px;
  }
  .ruler span {
    position: absolute;
    left: 0;
    top: 1px;
    padding-inline-start: 5px;
    height: 23px;
    border-left: 1px solid var(--edge);
    font-size: 11.5px;
    line-height: 14px;
    color: var(--faint);
    pointer-events: none;
  }
  .strip {
    position: relative;
    height: 54px;
    margin-bottom: 6px;
    border-radius: var(--r1);
    background: var(--raised);
    overflow: hidden;
  }
  .strip i {
    position: absolute;
    inset-block: 0;
    left: 0;
  }
  .wave {
    height: var(--lane);
    padding: 3px 0;
    overflow: hidden;
  }
  .wave > div {
    height: 100%;
  }
  .out {
    position: absolute;
    top: 24px;
    bottom: 4px;
    left: 0;
    background: var(--chrome);
    opacity: 0.74;
    pointer-events: none;
  }
  .frame {
    position: absolute;
    top: 24px;
    height: 54px;
    --frame: var(--text);
    border-block: 3px solid var(--frame);
    border-radius: var(--r1);
    pointer-events: none;
  }
  /* A part is chosen. */
  .cut {
    --frame: var(--accent-line);
  }
  .handle {
    position: absolute;
    top: -3px;
    bottom: -3px;
    left: -8px;
    width: 12px;
    border-radius: var(--r1) 0 0 var(--r1);
    background: var(--frame);
    cursor: ew-resize;
    pointer-events: auto;
    touch-action: none;
  }
  .handle.end {
    left: auto;
    right: -8px;
    border-radius: 0 var(--r1) var(--r1) 0;
  }
  /* A line to hold on to, and more room to hit than there is to see. */
  .handle::before {
    content: "";
    position: absolute;
    inset: 18px 5px;
    background: var(--stage);
  }
  .handle::after {
    content: "";
    position: absolute;
    inset: 0 -6px;
  }
  .marker {
    position: absolute;
    left: -5px;
    top: 12px;
    width: 10px;
    height: 12px;
    background: var(--mark);
    clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 68%, 0 100%);
  }
  .playhead {
    position: absolute;
    inset-block: 14px 4px;
    left: -1px;
    width: 2px;
    background: var(--accent-line);
    pointer-events: none;
  }
  .playhead b {
    position: absolute;
    top: -3px;
    left: -4px;
    width: 10px;
    height: 12px;
    border-radius: 2px 2px 5px 5px;
    background: var(--accent-line);
  }
  @media (max-width: 1000px) {
    .timeline {
      grid-template-columns: 118px minmax(0, 1fr);
      --lane: 24px;
    }
    .head {
      grid-template-columns: 24px 1fr;
    }
    .head span {
      display: none;
    }
    .time strong {
      font-size: 16px;
    }
  }
  /* The picture matters more than the sounds where there is no room for both. */
  @media (max-height: 520px) {
    .head,
    .wave {
      display: none;
    }
  }
</style>
