<script lang="ts">
  import { untrack } from "svelte";
  import Empty from "../components/Empty.svelte";
  import Icon from "../components/Icon.svelte";
  import Slider from "../components/Slider.svelte";
  import { copyFiles, copyToFit, editPicture, openInEditor, trash } from "../lib/actions";
  import type { LibraryClip } from "../lib/api";
  import { address } from "../lib/bridge";
  import { percent } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { commandKey, isTyping } from "../lib/keys";
  import { library } from "../lib/library.svelte";
  import { nextMark } from "../lib/marks";
  import { menu } from "../lib/menu.svelte";
  import { nav } from "../lib/nav.svelte";
  import { pictureOf } from "../lib/pictures";
  import { sheets, type Cut } from "../lib/sheets.svelte";
  import { app, updateClip } from "../lib/state.svelte";
  import { tip } from "../lib/tip.svelte";
  import ShareButton from "../share/ShareButton.svelte";
  import Details from "./Details.svelte";
  import { Player } from "./player.svelte";
  import Timeline from "./Timeline.svelte";

  let { clip }: { clip: LibraryClip } = $props();

  // The clip object changes with its title. The player only starts anew for another clip.
  const id = $derived(clip.id);
  const player = $derived.by(() => (void id, untrack(() => new Player(clip, nav.now.at))));
  const video = $derived(clip.kind !== "screenshot");
  const cut = $derived<Cut>({ clip, from: player.from, to: player.to, volumes: player.mixed ? $state.snapshot(player.volumes) : null });

  let width = $state(innerWidth);
  let zoom = $state(1);
  let timeline = $state<Timeline | null>(null);
  let stage = $state<HTMLElement | null>(null);
  const narrow = $derived(width < 1000);
  let peek = $state(false);

  $effect(() => {
    void id;
    zoom = 1;
  });

  const at = $derived(library.indexOf.get(clip.id) ?? -1);
  const newer = $derived(at > 0 ? library.shown[at - 1] : undefined);
  const older = $derived(at >= 0 ? library.shown[at + 1] : undefined);
  const go = (to: LibraryClip | undefined) => {
    if (!to) return;
    library.focus = to.id;
    nav.replace({ ...nav.now, clip: to.id, at: undefined });
  };

  function close() {
    const { clip: back, at: _, ...place } = nav.now;
    if (nav.canBack) nav.back();
    else nav.replace(place);
    // The keyboard goes on where it was.
    setTimeout(() => back && document.querySelector<HTMLElement>(`[data-clip="${CSS.escape(back)}"]`)?.focus());
  }

  const leave = () => (older ? go(older) : newer ? go(newer) : close());

  function mark() {
    const time = Math.round(player.time * 1000) / 1000;
    if (clip.markers.some((marker) => Math.abs(marker.at - time) < 0.05)) return;
    updateClip(clip.id, { markers: [...clip.markers, { at: time, label: "" }].sort((a, b) => a.at - b.at) });
  }

  /** Behind the end that was set before, a new start means the rest of the clip, and the other way round. */
  function startHere() {
    if (player.time >= player.to) player.setTo(clip.duration);
    player.setFrom(player.time);
  }
  function endHere() {
    if (player.time <= player.from) player.setFrom(0);
    player.setTo(player.time);
  }

  function jump(way: 1 | -1) {
    const to = nextMark(clip.markers, player.time, way);
    if (to !== undefined) player.seek(to);
  }

  function full() {
    if (document.fullscreenElement) document.exitFullscreen();
    else stage?.requestFullscreen().catch(() => {});
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || isTyping(event) || event.altKey || menu.open || sheets.open || app.finding || document.querySelector("dialog[open]")) return;
    const command = commandKey(event);
    const { key, code } = event;
    if (command) {
      if (code === "KeyC") event.shiftKey || !video ? copyFiles([clip.id], true) : copyToFit(cut, undefined, (seconds) => player.shorten(seconds));
      else return;
    } else if (key === "Escape") close();
    else if (key === "PageUp") go(newer);
    else if (key === "PageDown") go(older);
    else if (key === "Delete") {
      leave();
      trash([clip.id]);
    } else if (code === "KeyC") video ? copyToFit(cut, undefined, (seconds) => player.shorten(seconds)) : copyFiles([clip.id]);
    else if (code === "KeyF") updateClip(clip.id, { favorite: !clip.favorite });
    else if (!video) {
      if (key === "ArrowLeft") go(newer);
      else if (key === "ArrowRight") go(older);
      else if (code === "KeyE" && clip.trashed === null) editPicture(clip.id);
      else return;
    } else if (key === " " || code === "KeyK") {
      // A focused button would be pressed by the space bar as well.
      if (key === " " && event.target instanceof HTMLButtonElement) return;
      player.toggle();
    } else if (key === "ArrowLeft") player.seek(player.time - (event.shiftKey ? 5 : 1));
    else if (key === "ArrowRight") player.seek(player.time + (event.shiftKey ? 5 : 1));
    else if (code === "Comma") player.frame(-1);
    else if (code === "Period") player.frame(1);
    else if (key === "ArrowUp") jump(-1);
    else if (key === "ArrowDown") jump(1);
    else if (key === "Home") player.seek(player.from);
    else if (key === "End") player.seek(player.to);
    else if (code === "KeyI") startHere();
    else if (code === "KeyO") endHere();
    else if (code === "KeyM") mark();
    else if (code === "KeyL") player.loop = !player.loop;
    else if (code === "KeyE") openInEditor(clip);
    else if (code === "F11" || code === "KeyG") full();
    else return;
    event.preventDefault();
  }
</script>

<svelte:window {onkeydown} onresize={() => (width = innerWidth)} />

{#snippet tool(icon: Parameters<typeof Icon>[1]["name"], name: string, keys: string, act: () => void, on: boolean | undefined = undefined)}
  <button class={["btn icon bare", { lit: on }]} aria-label={name} aria-pressed={on} {@attach tip(name, keys)} onclick={act}><Icon name={icon} /></button>
{/snippet}

<div class={["view", { narrow }]} role="dialog" aria-label={clip.title}>
  {#if narrow}
    <div class="bar">
      {@render tool("back", t("action.close"), "Escape", close)}
      <h2 class="grow cut" dir="auto">{clip.title}</h2>
      {#if clip.trashed === null}<button class="btn icon" aria-label={t(video ? "clip.edit" : "clip.editPicture")} {@attach tip(t(video ? "clip.edit" : "clip.editPicture"), "KeyE")} onclick={() => (video ? openInEditor(clip) : editPicture(clip.id))}><Icon name={video ? "editor" : "brush"} /></button>{/if}
      {#if clip.trashed === null}<div class="share"><ShareButton {cut} shorten={(seconds) => player.shorten(seconds)} /></div>{/if}
      {@render tool("list", peek ? t("player.hideDetails") : t("player.showDetails"), "", () => (peek = !peek), peek)}
    </div>
  {/if}

  <!-- A click next to the picture closes, like everywhere. Escape does the same. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="stage" bind:this={stage} onclick={(event) => event.target === event.currentTarget && close()}>
    <button class="step" disabled={!newer} aria-label={t("player.previous")} {@attach tip(t("player.previous"), "PageUp")} onclick={() => go(newer)}><span class="mirror"><Icon name="back" size={26} /></span></button>
    {#key id}
      <div class="screen" style:aspect-ratio="{clip.width || 16} / {clip.height || 9}" style:--shape={(clip.width || 16) / (clip.height || 9)}>
        {#if !video}
          <img src={pictureOf(clip, "clip")} alt={clip.title} style:background-image="url({pictureOf(clip)})" />
        {:else if player.failed}
          <Empty icon="warning" title={t("player.failed")} text={t("player.failedText")} />
        {:else}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video src={address(`clip/${clip.id}`)} poster={address(`clip-thumb/${clip.id}`)} playsinline preload="auto" {@attach player.attach} onclick={player.toggle} ondblclick={full}></video>
        {/if}
      </div>
    {/key}
    <button class="step" disabled={!older} aria-label={t("player.next")} {@attach tip(t("player.next"), "PageDown")} onclick={() => go(older)}><span class="mirror"><Icon name="forward" size={26} /></span></button>
  </div>

  {#if video}
    <!-- After a click the space bar still means play, and not the button again. -->
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="deck" onclick={(event) => event.detail && (event.target as HTMLElement).closest("button")?.blur()}>
      <div class="controls">
        <div class="side">
          {@render tool("marker", t("player.addMarker"), "KeyM", mark)}
          {#if clip.markers.length}
            {@render tool("up", t("mark.previous"), "ArrowUp", () => jump(-1))}
            {@render tool("down", t("mark.next"), "ArrowDown", () => jump(1))}
          {/if}
          <span class="gap"></span>
          <button class="btn bare" {@attach tip(t("player.setStartHint"), "KeyI")} aria-label={t("player.setStart")} onclick={startHere}><Icon name="trimStart" size={17} /><span class="word">{t("player.setStart")}</span></button>
          <button class="btn bare" {@attach tip(t("player.setEndHint"), "KeyO")} aria-label={t("player.setEnd")} onclick={endHere}><Icon name="trimEnd" size={17} /><span class="word">{t("player.setEnd")}</span></button>
          {#if player.cut}{@render tool("reset", t("player.resetCut"), "", () => player.uncut())}{/if}
        </div>
        <div class="transport" dir="ltr">
          {@render tool("frameBack", t("player.frameBack"), "Comma", () => player.frame(-1))}
          <button class="play" aria-label={t("player.play")} {@attach tip(t("player.play"), "Space")} onclick={player.toggle}><Icon name={player.playing ? "pause" : "play"} size={20} /></button>
          {@render tool("frameNext", t("player.frameNext"), "Period", () => player.frame(1))}
        </div>
        <div class="side end">
          {@render tool("loop", t("player.loop"), "KeyL", () => (player.loop = !player.loop), player.loop)}
          {@render tool(player.muted || player.level === 0 ? "speakerOff" : "speaker", player.muted ? t("player.unmute") : t("player.mute"), "", () => (player.muted = !player.muted))}
          <div class="level"><Slider value={player.muted ? 0 : player.level} label={t("player.volume")} text={percent(player.level)} oninput={(level) => player.setLevel(level)} /></div>
          <span class="gap wide"></span>
          <span class="wide">{@render tool("minus", t("player.zoomOut"), "", () => timeline?.zoomTo(zoom / 1.6))}</span>
          <span class="wide">{@render tool("plus", t("player.zoomIn"), "", () => timeline?.zoomTo(zoom * 1.6))}</span>
          {@render tool("fullscreen", t("player.fullscreen"), "F11", full)}
        </div>
      </div>
      <Timeline bind:this={timeline} {player} bind:zoom />
    </div>
  {/if}

  {#if !narrow || peek}
    <aside><Details {clip} {cut} {player} onclose={narrow ? () => (peek = false) : close} onleave={leave} /></aside>
  {/if}
</div>

<style>
  .view {
    position: absolute;
    inset: 0;
    z-index: 30;
    display: grid;
    grid-template: minmax(0, 1fr) auto / minmax(0, 1fr) 316px;
    animation: appear var(--quick);
  }
  .stage {
    position: relative;
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr) 56px;
    align-items: center;
    min-height: 0;
    background: var(--shade);
    border-start-start-radius: var(--r3);
    container-type: size;
  }
  .stage:fullscreen {
    background: #000;
    grid-template-columns: 0 1fr 0;
  }
  .stage:fullscreen .step {
    display: none;
  }
  /* As large as the picture fits into both directions. */
  .screen {
    width: min(100cqw - 112px, (100cqh - 32px) * var(--shape));
    margin: auto;
    border-radius: var(--r2);
    background: #0b0c0d;
    box-shadow: var(--shadow);
    overflow: hidden;
    animation: grow var(--slow) var(--ease);
  }
  .stage:fullscreen .screen {
    width: min(100cqw, 100cqh * var(--shape));
    border-radius: 0;
  }
  video,
  img {
    display: block;
    width: 100%;
    height: 100%;
    background-size: cover;
    outline: none;
  }
  .step {
    display: grid;
    place-items: center;
    height: 88px;
    margin: 0 6px;
    border-radius: var(--r2);
    color: #fff;
    opacity: 0.7;
    transition:
      opacity var(--quick),
      background var(--quick);
  }
  .step:hover {
    opacity: 1;
    background: rgb(255 255 255 / 0.12);
  }
  .step:disabled {
    visibility: hidden;
  }
  .deck {
    grid-column: 1;
    min-width: 0;
    background: var(--chrome);
    container-type: inline-size;
  }
  /* In some languages these words are long. */
  @container (max-width: 900px) {
    .word {
      display: none;
    }
  }
  @container (max-width: 720px) {
    .gap {
      display: none;
    }
    .side .btn {
      padding: 0 6px;
    }
  }
  .controls {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 10px;
    padding: 9px 14px 7px;
  }
  .side {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }
  .end {
    justify-content: flex-end;
  }
  .gap {
    width: 1px;
    height: 18px;
    margin: 0 7px;
    background: var(--line);
  }
  .side .btn:not(.icon) {
    flex-shrink: 1;
    min-width: 0;
    padding: 0 9px;
  }
  .word {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lit {
    color: var(--accent-text);
  }
  .level {
    width: 84px;
    margin-inline-end: 4px;
    --slider-ground: var(--chrome);
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .play {
    display: grid;
    place-items: center;
    width: 48px;
    height: 38px;
    border-radius: var(--r1);
    background: var(--text);
    color: var(--stage);
    transition: transform var(--quick) var(--ease);
  }
  .play:active {
    transform: scale(0.95);
  }
  aside {
    grid-area: 1 / 2 / -1 / 3;
    min-height: 0;
  }
  .narrow {
    grid-template: 54px minmax(0, 1fr) auto / minmax(0, 1fr);
  }
  .narrow .stage {
    border-radius: 0;
    grid-template-columns: 44px minmax(0, 1fr) 44px;
  }
  .narrow .screen {
    width: min(100cqw - 88px, (100cqh - 20px) * var(--shape));
  }
  .narrow .step {
    margin: 0 2px;
  }
  .narrow aside {
    position: absolute;
    inset-block: 54px 0;
    inset-inline-end: 0;
    z-index: 2;
    width: min(320px, 90%);
    box-shadow: var(--shadow);
    animation: rise var(--quick) var(--ease);
  }
  .narrow .wide {
    display: none;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px 0 8px;
    background: var(--chrome);
    border-start-start-radius: var(--r3);
  }
  .share {
    width: 226px;
  }
  .share :global(.share) {
    height: 36px;
  }
</style>
