<script lang="ts">
  // What lies over the picture: a frame around the selected clip to move, size, turn and cut it, lines to
  // line it up with, the place of an effect, and the field for typing a text where it stands.
  import type { PictureClip, TextContent } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import * as edit from "./edit";
  import { catalog } from "./catalog.svelte";
  import { editor } from "./editor.svelte";
  import { fontOf } from "./text";
  import * as handles from "./place";
  import { player } from "./player.svelte";
  import { effectValue, mediaOf, placeOf, shownAt, valueAt, type Place } from "./scene";

  let { width, height, safe }: { width: number; height: number; safe: boolean } = $props();

  let lines = $state.raw<{ x: number[]; y: number[] }>({ x: [], y: [] });
  let note = $state.raw<string | null>(null);
  let layer = $state<HTMLElement | null>(null);

  const canvas = $derived(editor.project!.canvas);
  const aspect = $derived(canvas.width / canvas.height);
  const moment = $derived(editor.peek ?? editor.now);

  const naturalOf = (clip: PictureClip) => handles.naturalOf(clip, mediaOf(clip, editor.media), clip.content.type === "text" ? (player.sizeOfText(clip.id) ?? [0.2, 0.1]) : null, canvas);
  const placed = (clip: PictureClip, at = moment - clip.start) => placeOf(clip, at, naturalOf(clip), canvas);

  /** The selected clip, if it is on screen. While it plays, frames would only be in the way. */
  const clip = $derived(editor.picture && !editor.playing && moment >= editor.picture.start - 1e-4 && moment < edit.endOf(editor.picture) - 1e-4 ? editor.picture : null);
  const local = $derived(clip ? moment - clip.start : 0);
  const isLocked = $derived(!!clip && !!editor.project?.pictures.find((track) => track.clips.includes(clip))?.locked);
  const place = $derived(clip ? placed(clip) : null);
  const box = $derived(place && { x: place.x * width, y: place.y * height, w: place.width * width, h: place.height * height, turn: place.turn });
  /** The handle for turning goes inside if there is no room outside. */
  const turnsInside = $derived(!!box && (box.y - box.h / 2 < 34 || box.h > height * 0.9));

  const aimed = $derived(clip && editor.aiming !== null ? (clip.effects[editor.aiming] ?? null) : null);
  const aim = $derived.by(() => {
    const spec = aimed && catalog.effect(aimed.kind);
    if (!aimed || !spec || !place) return null;
    const read = (id: string) => {
      const param = spec.params.find((param) => param.id === id);
      return param ? effectValue(aimed, param, local) / 100 : null;
    };
    const [x, y] = [read("x"), read("y")];
    if (y === null) return null;
    return { x: x ?? 0.5, y, hasX: x !== null, w: read("width"), h: read("height") };
  });

  const pointAt = (event: PointerEvent): [number, number] => {
    const bounds = layer!.getBoundingClientRect();
    return [(event.clientX - bounds.left) / bounds.width, (event.clientY - bounds.top) / bounds.height];
  };

  /** Follows the pointer until it is let go. Escape takes everything back. */
  function drag(event: PointerEvent, move: (x: number, y: number, event: PointerEvent) => void, click?: () => void) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const node = event.currentTarget as HTMLElement;
    let moved = false;
    const [fromX, fromY] = [event.clientX, event.clientY];
    const onmove = (event: PointerEvent) => {
      if (!moved && Math.hypot(event.clientX - fromX, event.clientY - fromY) < 3) return;
      moved = true;
      move(...pointAt(event), event);
    };
    const stop = (keep: boolean) => {
      node.removeEventListener("pointermove", onmove);
      removeEventListener("keydown", onkey, true);
      lines = { x: [], y: [] };
      note = null;
      if (moved) editor.settle(keep);
      else if (keep) click?.();
    };
    const onup = () => stop(true);
    const onkey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      node.removeEventListener("lostpointercapture", onup);
      stop(false);
    };
    node.setPointerCapture(event.pointerId);
    node.addEventListener("pointermove", onmove);
    node.addEventListener("lostpointercapture", onup, { once: true });
    addEventListener("keydown", onkey, true);
  }

  const change = (id: string, how: (clip: PictureClip) => PictureClip) => editor.changePicture(id, how, false);

  function press(event: PointerEvent) {
    const [x, y] = pointAt(event);
    if (editor.playing) return void editor.pause();
    const under = shownAt(editor.project!, moment)
      .reverse()
      .filter(({ clip }) => clip.content.type !== "adjust" && !editor.project!.pictures.find((track) => track.clips.includes(clip))?.locked && handles.isInside(placed(clip), x, y, aspect));
    const mine = clip && !isLocked && under.find((shown) => shown.clip.id === clip.id);
    const first = under[0]?.clip;
    // What lies on top of the selected one is taken first, unless they are the same.
    const target = mine && (first === clip || !first || handles.isInside(placed(clip!), x, y, aspect) && !covers(first)) ? clip : first;
    if (!target) return editor.select([]);
    const wasChosen = target === clip;
    if (!wasChosen) editor.select([target.id]);
    // Whoever clicks a video that fills everything rarely wants to move it.
    if (!wasChosen && fills(placed(target))) return;
    move(event, target, x, y);
  }
  const covers = (other: PictureClip) => !fills(placed(other));
  const fills = (place: Place) => place.width > 0.98 && place.height > 0.98;

  function move(event: PointerEvent, clip: PictureClip, fromX: number, fromY: number) {
    const start = placed(clip);
    const at = moment - clip.start;
    drag(event, (x, y, now) => {
      let [toX, toY] = [start.x + x - fromX, start.y + y - fromY];
      // Straight along one direction.
      if (now.shiftKey) Math.abs((x - fromX) * aspect) > Math.abs(y - fromY) ? (toY = start.y) : (toX = start.x);
      const snapped = editor.snapping && !now.ctrlKey ? handles.snapMove(start, toX, toY, aspect, { x: 7 / width, y: 7 / height }) : { x: toX, y: toY, lines: { x: [], y: [] } };
      lines = snapped.lines;
      change(clip.id, (one) => ({ ...one, x: edit.setValue(one.x, at, snapped.x), y: edit.setValue(one.y, at, snapped.y) }));
    });
  }

  function scale(event: PointerEvent) {
    const target = clip!;
    const start = placed(target);
    const before = valueAt(target.scale, local);
    const far = (x: number, y: number) => Math.hypot(...handles.toLocal(start, x, y, aspect));
    const first = far(...pointAt(event));
    const at = local;
    drag(event, (x, y) => {
      let next = Math.min(50, Math.max(0.02, (before * far(x, y)) / first));
      // The size at which it fits exactly is worth a little pull.
      if (editor.snapping && Math.abs(next - 1) < 0.025) next = 1;
      change(target.id, (one) => ({ ...one, scale: edit.setValue(one.scale, at, next) }));
      note = `${Math.round(next * 100)}%`;
    });
  }

  function turn(event: PointerEvent) {
    const target = clip!;
    const start = placed(target);
    const before = valueAt(target.rotation, local);
    const angle = (x: number, y: number) => (Math.atan2(y - start.y, (x - start.x) * aspect) * 180) / Math.PI;
    let last = angle(...pointAt(event));
    let sum = 0;
    const at = local;
    drag(event, (x, y, now) => {
      const next = angle(x, y);
      // The short way round, so that it can be turned more than once.
      sum += ((next - last + 540) % 360) - 180;
      last = next;
      const degrees = now.shiftKey ? Math.round((before + sum) / 15) * 15 : handles.snapTurn(before + sum);
      change(target.id, (one) => ({ ...one, rotation: edit.setValue(one.rotation, at, degrees) }));
      note = `${Math.round(degrees)}°`;
    });
  }

  function cut(event: PointerEvent, edge: handles.Edge) {
    const target = clip!;
    const start = placed(target);
    const natural = naturalOf(target);
    const [fromX, fromY] = handles.toLocal(start, ...pointAt(event), aspect);
    const at = local;
    drag(event, (x, y) => {
      const [across, down] = handles.toLocal(start, x, y, aspect);
      const by = { left: fromX - across, right: across - fromX, top: fromY - down, bottom: down - fromY }[edge];
      change(target.id, () => handles.cutEdge(target, at, natural, canvas, edge, by));
    });
  }

  /** Moves the place of an effect, which is counted in percent of the clip. */
  function moveAim(event: PointerEvent, what: "place" | "size") {
    const [target, index, at, start] = [clip!, editor.aiming!, local, place!];
    drag(event, (x, y) => {
      const [across, down] = handles.toLocal(start, x, y, aspect);
      const [px, py] = [(across / (start.width * aspect) + 0.5) * 100, (down / start.height + 0.5) * 100];
      const values: Record<string, number> = what === "place" ? { ...(aim!.hasX ? { x: px } : {}), y: py } : { width: Math.abs(px - aim!.x * 100) * 2, height: Math.abs(py - aim!.y * 100) * 2 };
      change(target.id, (one) => ({
        ...one,
        effects: one.effects.with(index, {
          ...one.effects[index],
          params: { ...one.effects[index].params, ...Object.fromEntries(Object.entries(values).map(([id, value]) => [id, edit.setValue(one.effects[index].params[id] ?? { value: 50, keys: [] }, at, Math.min(100, Math.max(0, value)))])) },
        }),
      }));
    });
  }

  // Typing ---------------------------------------------------------------------------------------------

  const typed = $derived(editor.typing ? (editor.project?.pictures.flatMap((track) => track.clips).find((one) => one.id === editor.typing) ?? null) : null);
  const words = $derived(typed?.content.type === "text" ? (typed.content as TextContent) : null);
  const spot = $derived(typed && placed(typed));

  function write(text: string) {
    const id = typed!.id;
    change(id, (one) => ({ ...one, content: { ...(one.content as TextContent), text } }));
  }
  function grow(node: HTMLTextAreaElement) {
    const fit = () => {
      node.style.height = "0";
      node.style.height = `${node.scrollHeight}px`;
    };
    $effect(() => {
      void [words, width];
      fit();
    });
    node.focus();
    node.select();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="layer"
  bind:this={layer}
  style:width="{width}px"
  style:height="{height}px"
  dir="ltr"
  onpointerdown={press}
  ondblclick={() => clip?.content.type === "text" && (editor.typing = clip.id)}
>
  {#if safe}
    <!-- What the apps draw over a video: names and buttons. -->
    <div class="safe" aria-hidden="true"><span>{t("editor.safeText")}</span></div>
  {/if}
  {#each lines.x as x (x)}<i class="line" style:left="{x * width}px" style:top="0" style:width="1px" style:height="100%"></i>{/each}
  {#each lines.y as y (y)}<i class="line" style:top="{y * height}px" style:left="0" style:height="1px" style:width="100%"></i>{/each}

  {#if box && clip && !typed && !isLocked}
    <div class="box" style:width="{box.w}px" style:height="{box.h}px" style:transform="translate({box.x - box.w / 2}px, {box.y - box.h / 2}px) rotate({box.turn}rad)">
      {#if aimed && aim}
        <span class="aim" style:left="{aim.x * 100}%" style:top="{aim.y * 100}%" onpointerdown={(event) => moveAim(event, "place")}></span>
        {#if aim.w !== null && aim.h !== null}
          <span class="area" style:left="{(aim.x - aim.w / 2) * 100}%" style:top="{(aim.y - aim.h / 2) * 100}%" style:width="{aim.w * 100}%" style:height="{aim.h * 100}%"></span>
          <span class="corner" style:left="{(aim.x + aim.w / 2) * 100}%" style:top="{(aim.y + aim.h / 2) * 100}%" style:cursor="nwse-resize" onpointerdown={(event) => moveAim(event, "size")}></span>
        {/if}
      {:else}
        {#each [[0, 0], [1, 0], [0, 1], [1, 1]] as [x, y] (`${x}${y}`)}
          <span class="corner" style:left="{x * 100}%" style:top="{y * 100}%" style:cursor={x === y ? "nwse-resize" : "nesw-resize"} onpointerdown={scale}></span>
        {/each}
        {#if clip.content.type !== "text"}
          {#each ["left", "top", "right", "bottom"] as const as edge (edge)}<span class={["edge", edge]} onpointerdown={(event) => cut(event, edge)}></span>{/each}
        {/if}
        <span class={["turn", { inside: turnsInside }]} onpointerdown={turn}></span>
      {/if}
    </div>
    {#if note}<output class="note num" style:transform="translate({Math.min(width - 60, Math.max(0, box.x - 26))}px, {Math.min(height - 30, Math.max(4, box.y - 12))}px)">{note}</output>{/if}
  {/if}

  {#if typed && words && spot}
    {const size = $derived(words.size * height * valueAt(typed.scale, Math.max(0, moment - typed.start)))}
    <!-- svelte-ignore a11y_autofocus -->
    <textarea
      {@attach grow}
      aria-label={t("editor.text")}
      placeholder={t("editor.typeHere")}
      spellcheck="false"
      rows="1"
      value={words.text}
      style:font={fontOf(words, size)}
      style:line-height={words.lineHeight}
      style:letter-spacing="{words.letterSpacing}em"
      style:color={words.color}
      style:text-align={words.align}
      style:-webkit-text-stroke={words.outline ? `${words.outline * size * 0.32}px ${words.outlineColor}` : "0"}
      style:background={words.boxColor ?? "transparent"}
      style:width="{Math.max(0.3, Math.min(0.96, spot.width + 0.12)) * width}px"
      style:left="{spot.x * width}px"
      style:top="{spot.y * height}px"
      style:rotate="{spot.turn}rad"
      onpointerdown={(event) => event.stopPropagation()}
      oninput={(event) => write(event.currentTarget.value)}
      onblur={() => (editor.settle(), (editor.typing = null))}
      onkeydown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape" || (event.key === "Enter" && (event.ctrlKey || event.metaKey))) event.currentTarget.blur();
      }}
    ></textarea>
  {/if}
</div>

<style>
  .layer {
    position: absolute;
    inset: 0;
    margin: auto;
    touch-action: none;
  }
  .box {
    position: absolute;
    top: 0;
    left: 0;
    outline: 1.5px solid var(--accent-line);
    outline-offset: -0.75px;
    pointer-events: none;
  }
  .box span {
    position: absolute;
    pointer-events: auto;
  }
  .corner {
    width: 11px;
    height: 11px;
    margin: -5.5px 0 0 -5.5px;
    border-radius: 3px;
    background: #fff;
    box-shadow: 0 0 0 1.5px var(--accent-line), 0 1px 4px rgb(0 0 0 / 0.5);
  }
  /* Easier to hit than they look. */
  .corner::after,
  .turn::after,
  .aim::after {
    content: "";
    position: absolute;
    inset: -8px;
  }
  .edge {
    background: #fff;
    border-radius: 2px;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.35);
  }
  .edge::after {
    content: "";
    position: absolute;
    inset: -7px;
  }
  .left,
  .right {
    top: calc(50% - 11px);
    width: 4px;
    height: 22px;
    cursor: ew-resize;
  }
  .top,
  .bottom {
    left: calc(50% - 11px);
    width: 22px;
    height: 4px;
    cursor: ns-resize;
  }
  .left {
    left: -2px;
  }
  .right {
    right: -2px;
  }
  .top {
    top: -2px;
  }
  .bottom {
    bottom: -2px;
  }
  .turn {
    left: calc(50% - 6px);
    top: -28px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 0 0 1.5px var(--accent-line), 0 1px 4px rgb(0 0 0 / 0.5);
    cursor: grab;
  }
  .turn.inside {
    top: 16px;
  }
  .aim {
    width: 22px;
    height: 22px;
    margin: -11px 0 0 -11px;
    border: 2px solid #fff;
    border-radius: 50%;
    box-shadow: 0 0 0 1.5px var(--accent-line), 0 1px 6px rgb(0 0 0 / 0.6);
    cursor: move;
  }
  .box .area {
    border: 1.5px dashed #fff;
    pointer-events: none;
    mix-blend-mode: difference;
  }
  .line {
    position: absolute;
    background: #fff;
    box-shadow: 0 0 0 0.5px rgb(0 0 0 / 0.5);
    pointer-events: none;
  }
  .note {
    position: absolute;
    top: 0;
    left: 0;
    padding: 3px 8px;
    border-radius: var(--r1);
    background: rgb(10 11 12 / 0.82);
    color: #fff;
    font-size: 13px;
    font-weight: 640;
    pointer-events: none;
  }
  .safe {
    position: absolute;
    inset: 9% 16% 21% 5%;
    border: 1px dashed rgb(255 255 255 / 0.65);
    border-radius: 4px;
    box-shadow: 0 0 0 200vmax rgb(0 0 0 / 0.28);
    clip-path: inset(-9999px);
    pointer-events: none;
  }
  .safe span {
    position: absolute;
    inset: 6px 8px auto;
    color: #fff;
    font-size: 11.5px;
    text-align: center;
    text-shadow: 0 1px 3px #000;
  }
  .layer:has(.safe) {
    overflow: hidden;
  }
  textarea {
    position: absolute;
    translate: -50% -50%;
    display: block;
    padding: 0 0.1em;
    border: 0;
    outline: 1.5px solid var(--accent-line);
    outline-offset: 4px;
    resize: none;
    overflow: hidden;
    paint-order: stroke fill;
    user-select: text;
  }
  textarea::placeholder {
    color: inherit;
    opacity: 0.5;
  }
</style>
