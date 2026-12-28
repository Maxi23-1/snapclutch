<script lang="ts">
  // The tracks and everything that is done on them with the pointer.
  import { flushSync, onDestroy, onMount } from "svelte";
  import Icon from "../components/Icon.svelte";
  import type { Id, PictureClip, Project, SoundClip } from "../lib/api";
  import { markColour } from "../lib/colours";
  import { t } from "../lib/i18n.svelte";
  import { openContextMenu, openMenu, type MenuItem } from "../lib/menu.svelte";
  import { tip } from "../lib/tip.svelte";
  import { pulse } from "./beats.svelte";
  import Cursor from "./Cursor.svelte";
  import { RULER, clockLabel, drawBeats, drawClip, drawRuler, forgetWidths, levelFromY, levelToY, prepare, readTheme } from "./draw";
  import * as edit from "./edit";
  import { editor } from "./editor.svelte";
  import { animate, forgetPaint, isStill, paintNow, paintSoon } from "./frames";
  import { laneAt, laneOf, layLanes, type Lane } from "./lanes";
  import Overview from "./Overview.svelte";
  import { transitionLengths } from "./scene";
  import { strips } from "./strips.svelte";
  import { firstBeatIn, gridStep, nearestLine } from "./tempo";
  import { tiles } from "./tiles";
  import TrackHead from "./TrackHead.svelte";
  import { ui, type Landing } from "./ui.svelte";
  import { waves } from "./waves.svelte";

  let { menu }: { menu: (at: number, clip: edit.AnyClip | null) => MenuItem[] } = $props();

  type Joint = { clip: Id; side: "enter" | "leave" };

  const { view } = editor;
  let canvas = $state<HTMLCanvasElement | null>(null);
  let over = $state<HTMLCanvasElement | null>(null);
  /** Pixels scrolled down. */
  let top = $state(0);
  let hovered = $state<Id | null>(null);
  let cursorStyle = $state("default");
  /** A moment that something snapped to. */
  let guide = $state<number | null>(null);
  let lifted = $state.raw<Set<Id>>(new Set());
  /** A rectangle that selects what it touches. */
  let net = $state.raw<{ from: number; to: number; y0: number; y1: number } | null>(null);
  /** What a drag has come to, in words at the pointer. */
  let note = $state.raw<{ text: string; x: number; y: number } | null>(null);

  const layout = $derived(layLanes(editor.project, view.height - RULER, editor.lines));
  const lanes = $derived(layout.lanes);
  const deepest = $derived(Math.max(0, layout.height - (view.height - RULER)));
  $effect(() => {
    if (top > deepest) top = deepest;
  });

  const xOf = (at: number) => (at - view.from) * view.scale;
  const timeAt = (x: number) => view.from + x / view.scale;
  const yOf = (lane: Lane) => RULER + lane.y - top;
  const laneUnder = (y: number) => laneAt(lanes, y - RULER + top);
  const nameOf = (clip: edit.AnyClip) =>
    "content" in clip
      ? clip.content.type === "text" ? clip.content.text.replace(/\s+/g, " ").trim() || t("editor.text") : clip.name || t(clip.content.type === "adjust" ? "editor.adjust" : "editor.colour")
      : clip.name || editor.media.get(edit.sourceOf(clip) ?? "")?.name || "";

  /** The clips of each track from left to right. The last one drawn lies on top. */
  const rows = $derived(lanes.map((lane) => [...(lane.track.clips as edit.AnyClip[])].sort((a, b) => a.start - b.start)));

  $effect(() => {
    for (const media of editor.project?.media ?? []) media.sounds.forEach((_, stream) => waves.learn(`${media.id}.${stream}`, media.duration));
  });

  // Painting -------------------------------------------------------------------------------------------

  let themeVersion = $state(0);
  onMount(() => {
    const watcher = new MutationObserver(() => themeVersion++);
    watcher.observe(document.documentElement, { attributeFilter: ["data-theme", "style"] });
    document.fonts.ready.then(() => (forgetWidths(), themeVersion++));
    return () => watcher.disconnect();
  });
  const theme = $derived.by(() => (void themeVersion, readTheme()));

  /** The clips, and what is drawn over them. They are painted when something about them changed. */
  const [scene, marks] = [{}, {}];
  onDestroy(() => [scene, marks].forEach(forgetPaint));

  $effect(() => {
    const { clips, main, lines, joint, beaten, length } = editor;
    const { from, scale, width, height } = view;
    void [waves.version, strips.version];
    const node = canvas;
    const [look, sorted, all, over, scrolled, taken, beats, media] = [theme, rows, lanes, hovered, top, lifted, editor.grid ? editor.tempo : null, editor.media];
    if (!node) return;
    void scrolled;
    const solo = editor.project?.sounds.some((track) => track.solo) ?? false;
    const known = new Map([...beaten].map((name) => [name, pulse.of(name)?.beats ?? null]));
    const paintAll = () => {
      tiles.begin();
      const pen = prepare(node, width, height);
      pen.save();
      pen.beginPath();
      pen.rect(0, RULER, width, height - RULER);
      pen.clip();
      const seen = { from, scale, width };
      const later: (() => void)[] = [];
      all.forEach((lane, index) => {
        const y = yOf(lane);
        if (y > height || y + lane.height < RULER) return;
        const { track } = lane;
        pen.fillStyle = look.card;
        pen.globalAlpha = look.light ? 0.9 : 0.62;
        pen.fillRect(0, y, width, lane.height);
        pen.globalAlpha = 1;
        const silent = "hidden" in track ? track.hidden : track.muted || (solo && !track.solo);
        for (const clip of sorted[index]) {
          const isLifted = taken.has(clip.id);
          const one = () =>
            drawClip(pen, look, clip, media.get(edit.sourceOf(clip) ?? ""), nameOf(clip), {
              color: "color" in track ? track.color : 0, selected: clips.has(clip.id), main: main === clip.id, hovered: over === clip.id, silent, lifted: isLifted, lines,
              joint: joint?.clip === clip.id ? joint.side : null, beats: "media" in clip ? (known.get(clip.media) ?? null) : null,
            }, seen, y, lane.height);
          if (isLifted) later.push(one);
          else one();
        }
        if ("locked" in track && track.locked) {
          pen.fillStyle = look.stage;
          pen.globalAlpha = 0.4;
          pen.fillRect(0, y, width, lane.height);
          pen.globalAlpha = 1;
        }
      });
      later.forEach((one) => one());
      pen.restore();
      if (beats) drawBeats(pen, look, beats, from, scale, width, height - RULER);
      drawRuler(pen, look, from, scale, width, length);
      if (tiles.behind) paintSoon(scene, paintAll);
    };
    paintSoon(scene, paintAll);
  });

  $effect(() => {
    const { range, carried, project } = editor;
    const { width, height } = view;
    void [view.from, view.scale, top];
    const [look, snapped, node, target, caught, all, said] = [theme, guide, over, landing, net, lanes, note];
    if (!node) return;
    paintSoon(marks, () => {
      const pen = prepare(node, width, height);
      if (range) {
        const [x0, x1] = [Math.max(-4, xOf(range.from)), Math.min(width + 4, xOf(range.to))];
        pen.fillStyle = look.accent;
        pen.globalAlpha = 0.17;
        if (range.tracks) for (const lane of all) if (range.tracks.has(lane.track.id)) pen.fillRect(x0, yOf(lane), x1 - x0, lane.height);
        if (!range.tracks) pen.fillRect(x0, RULER, x1 - x0, height);
        pen.globalAlpha = 1;
        pen.fillRect(x0, RULER - 6, x1 - x0, 4);
        for (const [x, way] of [[x0, 1], [x1, -1]] as const) {
          pen.fillRect(x - (way > 0 ? 0 : 1.5), RULER - 6, 1.5, height);
          pen.beginPath();
          pen.moveTo(x, RULER - 6);
          pen.lineTo(x + way * 9, RULER - 6);
          pen.lineTo(x, RULER + 5);
          pen.fill();
        }
      }
      for (const marker of project?.markers ?? []) {
        const x = Math.round(xOf(marker.at));
        if (x < -8 || x > width + 8) continue;
        pen.fillStyle = look.kinds[markColour(marker)];
        pen.globalAlpha = 0.4;
        pen.fillRect(x, RULER, 1, height);
        pen.globalAlpha = 1;
        pen.beginPath();
        pen.moveTo(x - 4.5, RULER - 13);
        pen.lineTo(x + 5.5, RULER - 13);
        pen.lineTo(x + 5.5, RULER - 3);
        pen.lineTo(x + 0.5, RULER - 7);
        pen.lineTo(x - 4.5, RULER - 3);
        pen.fill();
      }
      pen.save();
      pen.beginPath();
      pen.rect(0, RULER, width, height - RULER);
      pen.clip();
      if (caught) {
        const [x0, x1] = [xOf(caught.from), xOf(caught.to)];
        pen.fillStyle = look.text;
        pen.globalAlpha = 0.1;
        pen.fillRect(x0, caught.y0, x1 - x0, caught.y1 - caught.y0);
        pen.globalAlpha = 0.55;
        pen.strokeStyle = look.text;
        pen.lineWidth = 1;
        pen.strokeRect(Math.round(x0) + 0.5, Math.round(caught.y0) + 0.5, x1 - x0, caught.y1 - caught.y0);
        pen.globalAlpha = 1;
      }
      if (carried && target) {
        pen.fillStyle = look.text;
        pen.strokeStyle = look.text;
        if (target.box) {
          const { x, y, w, h } = target.box;
          pen.globalAlpha = 0.22;
          pen.beginPath();
          pen.roundRect(x, y, w, h, look.corner);
          pen.fill();
          pen.globalAlpha = 0.9;
          pen.lineWidth = 1.5;
          pen.setLineDash([4, 4]);
          pen.stroke();
          pen.setLineDash([]);
          pen.globalAlpha = 1;
        }
        if (target.cut !== null) {
          const lane = laneOf(all, target.track);
          pen.fillRect(xOf(target.cut) - 1.5, (lane ? yOf(lane) : RULER) - 3, 3, (lane?.height ?? 60) + 6);
        }
      }
      if (snapped !== null) {
        pen.strokeStyle = look.text;
        pen.globalAlpha = 0.85;
        pen.lineWidth = 1;
        pen.setLineDash([3, 4]);
        pen.beginPath();
        pen.moveTo(Math.round(xOf(snapped)) + 0.5, RULER);
        pen.lineTo(Math.round(xOf(snapped)) + 0.5, height);
        pen.stroke();
        pen.setLineDash([]);
        pen.globalAlpha = 1;
      }
      pen.restore();
      if (said) {
        pen.font = `620 11.5px "Inter Variable", system-ui, sans-serif`;
        pen.textBaseline = "middle";
        pen.textAlign = "center";
        const wide = pen.measureText(said.text).width + 16;
        const x = Math.min(width - wide / 2 - 4, Math.max(wide / 2 + 4, said.x));
        pen.fillStyle = look.text;
        pen.beginPath();
        pen.roundRect(x - wide / 2, said.y - 11, wide, 22, 5);
        pen.fill();
        pen.fillStyle = look.stage;
        pen.fillText(said.text, x, said.y + 1);
      }
    });
  });

  // Pointer --------------------------------------------------------------------------------------------

  type Hit =
    | { kind: "ruler" }
    | { kind: "none" }
    | { kind: "lane"; lane: Lane }
    | { kind: "range"; side: "from" | "to" }
    | { kind: "marker"; at: number }
    | { kind: "body"; clip: edit.AnyClip; lane: Lane }
    | { kind: "start" | "end" | "fadeIn" | "fadeOut" | "line"; clip: edit.AnyClip; lane: Lane }
    | { kind: "point"; clip: SoundClip; lane: Lane; index: number }
    | { kind: "key"; clip: PictureClip; lane: Lane; at: number }
    | { kind: "joint"; clip: PictureClip; lane: Lane; side: Joint["side"] };

  const CURSORS: Record<Hit["kind"], string> = {
    ruler: "default", lane: "default", none: "default", range: "ew-resize", marker: "ew-resize", body: "grab", start: "ew-resize", end: "ew-resize", fadeIn: "pointer", fadeOut: "pointer", line: "copy", point: "move", key: "ew-resize", joint: "pointer",
  };

  function hitAt(x: number, y: number): Hit {
    const { range, project } = editor;
    if (range && (y < RULER || !range.tracks)) {
      const grip = y < RULER + 6 ? 7 : 0;
      if (Math.abs(x - xOf(range.from)) < grip) return { kind: "range", side: "from" };
      if (Math.abs(x - xOf(range.to)) < grip) return { kind: "range", side: "to" };
    }
    if (y < RULER) {
      const marker = y > RULER - 15 && project?.markers.find((marker) => Math.abs(xOf(marker.at) - x) < 6);
      return marker ? { kind: "marker", at: marker.at } : { kind: "ruler" };
    }
    const lane = laneUnder(y);
    if (!lane || typeof lane === "string") return { kind: "none" };
    const inside = y - yOf(lane);
    if (inside < 0 || inside > lane.height || edit.isLocked(lane.track)) return { kind: "lane", lane };
    const clip = rows[lanes.indexOf(lane)].findLast((clip) => x >= xOf(clip.start) - 2 && x <= xOf(edit.endOf(clip)) + 2);
    if (!clip) return { kind: "lane", lane };
    const [left, right] = [xOf(clip.start), xOf(edit.endOf(clip))];
    const long = right - left;
    const isChosen = editor.clips.has(clip.id);
    if (!edit.isPicture(clip)) {
      if (editor.lines) {
        const index = clip.points.findIndex(([at, level]) => Math.hypot(x - left - at * view.scale, inside - levelToY(level, 0, lane.height)) < 9);
        if (index >= 0) return { kind: "point", clip, lane, index };
      } else if (long > 60 && (isChosen || hovered === clip.id)) {
        const near = (at: number) => Math.hypot(x - Math.min(Math.max(at, left + 14), right - 15), inside - 8) < 8;
        if (near(left + clip.fadeIn * view.scale)) return { kind: "fadeIn", clip, lane };
        if (near(right - clip.fadeOut * view.scale)) return { kind: "fadeOut", clip, lane };
      }
    } else if (isChosen && inside > lane.height - 17) {
      const at = edit.keyTimes(clip).find((at) => Math.abs(left + at * view.scale - x) < 6);
      if (at !== undefined) return { kind: "key", clip, lane, at };
    }
    // Small clips keep a middle to take them by.
    const grip = Math.min(9, long / 4);
    if (x < left + grip) return { kind: "start", clip, lane };
    if (x > right - grip) return { kind: "end", clip, lane };
    if (edit.isPicture(clip)) {
      const [enter, leave] = transitionLengths(clip);
      if (clip.enter && x < left + Math.max(16, enter * view.scale)) return { kind: "joint", clip, lane, side: "enter" };
      if (clip.leave && x > right - Math.max(16, leave * view.scale)) return { kind: "joint", clip, lane, side: "leave" };
    }
    return { kind: editor.lines && !edit.isPicture(clip) ? "line" : "body", clip, lane };
  }

  /** Pulls a moment towards edges, the playhead, markers and beats. */
  function snap(at: number, except: Set<Id> = new Set(), playhead = true): number {
    if (!editor.snapping) {
      guide = null;
      return edit.whole(at);
    }
    const near = 7 / view.scale;
    let best: number | null = null;
    const places = [0, ...(playhead ? [editor.now] : []), ...(editor.project?.markers.map((marker) => marker.at) ?? [])];
    if (editor.tempo && editor.grid) places.push(nearestLine(editor.tempo, at, Math.min(1, gridStep(editor.tempo, view.scale, 24))));
    for (const clips of rows) {
      for (const clip of clips) {
        if (except.has(clip.id)) continue;
        places.push(clip.start, edit.endOf(clip));
        if (!edit.isPicture(clip) && editor.beaten.has(clip.media) && at > clip.start && at < edit.endOf(clip)) {
          const beat = pulse.of(clip.media)?.beats.map((beat) => clip.start + (clip.reverse ? clip.from + clip.length * clip.speed - beat : beat - clip.from) / clip.speed).reduce((a, b) => (Math.abs(b - at) < Math.abs(a - at) ? b : a));
          if (beat !== undefined) places.push(beat);
        }
      }
    }
    for (const place of places) if (Math.abs(place - at) < Math.min(near, best === null ? Infinity : Math.abs(best - at))) best = place;
    guide = best;
    return edit.whole(best ?? at);
  }

  /** A drag is going on. */
  let busy = false;

  function place(event: PointerEvent | MouseEvent | WheelEvent): [number, number] {
    const box = over!.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top];
  }

  function hover(event: PointerEvent) {
    if (busy) return;
    const hit = hitAt(...place(event));
    cursorStyle = hit.kind === "body" && event.altKey && editor.clips.has(hit.clip.id) ? "col-resize" : CURSORS[hit.kind];
    hovered = "clip" in hit ? hit.clip.id : null;
    editor.pointed = "clip" in hit ? (hit.kind === "start" || hit.kind === "end" ? "edge" : edit.isPicture(hit.clip) ? "picture" : "sound") : null;
  }

  function down(event: PointerEvent) {
    view.stop();
    if (event.button === 1) return pan(event);
    if (event.button !== 0 || !editor.project) return;
    const [x, y] = place(event);
    const hit = hitAt(x, y);
    event.preventDefault();
    (document.activeElement as HTMLElement | null)?.blur?.();
    if (hit.kind !== "joint") editor.joint = null;

    if (hit.kind === "ruler") return event.shiftKey ? markRange(event, x) : scrub(event);
    if (hit.kind === "range") return resizeRange(event, hit.side);
    if (hit.kind === "marker") return moveMarker(event, hit.at);
    if (hit.kind === "lane" || hit.kind === "none") return catchClips(event, x, y);
    if (event.shiftKey && hit.kind === "body" && !edit.isPicture(hit.clip)) return markRange(event, x, new Set([hit.lane.track.id]));
    if (hit.kind === "start" || hit.kind === "end") return trimClip(event, hit.clip, hit.kind);
    if (hit.kind === "fadeIn" || hit.kind === "fadeOut") return fade(event, hit.clip as SoundClip, hit.kind);
    if (hit.kind === "joint") return stretchJoint(event, hit.clip, hit.side);
    if (hit.kind === "key") return moveKey(event, hit.clip, hit.at);
    if (hit.kind === "point") return movePoint(event, hit.clip, hit.index, hit.lane);
    if (hit.kind === "line") {
      const clip = hit.clip as SoundClip;
      const inside = edit.whole(timeAt(x) - clip.start);
      const points = [...(clip.points.length ? clip.points : []), [inside, edit.lineAt(clip.points, inside)] as [number, number]].sort((a, b) => a[0] - b[0]);
      editor.preview(edit.mapClips(editor.project, new Set([clip.id]), (one) => ({ ...one, points })));
      return movePoint(event, { ...clip, points }, points.findIndex((point) => point[0] === inside), hit.lane);
    }
    if (event.altKey && editor.clips.has(hit.clip.id) && !edit.isEndless(hit.clip)) return slipClip(event, hit.clip);
    moveClips(event, hit.clip, hit.lane);
  }

  function scrub(event: PointerEvent) {
    if (editor.playing || editor.winding) editor.pause();
    drag(event, (x) => {
      const at = Math.min(Math.max(0, timeAt(x)), Math.max(editor.length, 0));
      const to = snap(at, undefined, false);
      editor.go(to, guide !== null);
    }, () => {}, true);
  }

  /** Moves the picture like a sheet of paper. */
  function pan(event: PointerEvent) {
    event.preventDefault();
    const node = over!;
    node.setPointerCapture(event.pointerId);
    let [x, y, at] = [event.clientX, event.clientY, event.timeStamp];
    let speed = 0;
    busy = true;
    cursorStyle = "grabbing";
    const move = (event: PointerEvent) => {
      const [across, passed] = [x - event.clientX, Math.max(1, event.timeStamp - at)];
      view.push(across);
      top = Math.min(deepest, Math.max(0, top + y - event.clientY));
      speed += (across / passed - speed) * Math.min(1, passed / 40);
      [x, y, at] = [event.clientX, event.clientY, event.timeStamp];
    };
    const end = (event: PointerEvent) => {
      node.removeEventListener("pointermove", move);
      busy = false;
      cursorStyle = "default";
      // Held still before letting go, it stays there.
      if (event.timeStamp - at < 60) view.coast(speed);
    };
    node.addEventListener("pointermove", move);
    node.addEventListener("lostpointercapture", end, { once: true });
  }

  /**
   * Follows the pointer until it is let go. `move` also runs while the picture scrolls because the pointer
   * waits at its edge. Escape takes everything back.
   */
  function drag(start: PointerEvent, move: (x: number, y: number, event: PointerEvent) => void, end: (x: number, y: number, moved: boolean) => void, atOnce = false, cancel?: () => void) {
    const node = over!;
    node.setPointerCapture(start.pointerId);
    let last = start;
    let moved = atOnce;
    let due = false;
    busy = true;
    const step = () => {
      due = false;
      if (moved) move(...place(last), last);
    };
    const onmove = (event: PointerEvent) => {
      if (!moved && Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) < 4) return;
      moved = true;
      last = event;
      // Mice report more often than the screen can show.
      due = true;
    };
    const waiting = animate((passed) => {
      if (!moved) return true;
      const [x, y] = place(last);
      // The farther out, the faster.
      const past = (by: number) => Math.min(3, Math.max(0, by / 24)) * 0.7 * passed;
      const [across, down] = [past(x - view.width + 24) - (view.from > 0 ? past(24 - x) : 0), past(y - view.height + 18) - (y > RULER / 2 ? past(RULER + 8 - y) : 0)];
      if (across) view.push(across);
      if (deepest && down) top = Math.min(deepest, Math.max(0, top + down));
      if (due || across || (deepest && down)) step();
      return true;
    });
    const stop = () => {
      waiting();
      node.removeEventListener("pointermove", onmove);
      node.removeEventListener("pointerup", onup);
      node.removeEventListener("pointercancel", oncancel);
      removeEventListener("keydown", onkey, true);
      if (node.hasPointerCapture(start.pointerId)) node.releasePointerCapture(start.pointerId);
      busy = false;
      guide = null;
      lifted = new Set();
      net = note = null;
      editor.peek = null;
    };
    const onup = () => {
      if (due) step();
      const [x, y] = place(last);
      stop();
      end(x, y, moved);
      guide = null;
    };
    const oncancel = () => {
      stop();
      cancel?.();
    };
    const onkey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      oncancel();
    };
    node.addEventListener("pointermove", onmove);
    node.addEventListener("pointerup", onup);
    node.addEventListener("pointercancel", oncancel);
    addEventListener("keydown", onkey, true);
    if (atOnce) step();
  }

  /** Selects every clip that a rectangle touches. A click on nothing goes there. */
  function catchClips(event: PointerEvent, x0: number, y0: number) {
    const add = event.ctrlKey || event.metaKey || event.shiftKey;
    const before = [...editor.clips];
    const [anchor, high] = [timeAt(x0), y0 + top];
    drag(
      event,
      (x, y) => {
        const [from, to] = [anchor, timeAt(x)].sort((a, b) => a - b);
        const [first, last] = [high - top, y].sort((a, b) => a - b);
        net = { from, to, y0: first, y1: last };
        const caught = lanes.flatMap((lane, index) => (edit.isLocked(lane.track) || yOf(lane) > last || yOf(lane) + lane.height < first ? [] : rows[index].filter((clip) => clip.start < to && edit.endOf(clip) > from).map((clip) => clip.id)));
        const ids = new Set([...(add ? before : []), ...caught]);
        if (ids.size !== editor.clips.size || [...ids].some((id) => !editor.clips.has(id))) editor.select(ids);
      },
      (x, _y, moved) => {
        if (moved) return;
        if (!add) editor.select([]);
        editor.setRange(null);
        editor.go(Math.max(0, timeAt(x)));
      },
      false,
      () => editor.select(before, { alone: true }),
    );
  }

  function markRange(event: PointerEvent, x: number, tracks: Set<Id> | null = null) {
    const start = snap(Math.max(0, timeAt(x)));
    const before = editor.range;
    drag(
      event,
      (x) => {
        const at = snap(Math.min(editor.length, Math.max(0, timeAt(x))));
        editor.setRange({ from: Math.min(start, at), to: Math.max(start, at), tracks });
        sayRange(x);
      },
      (_x, _y, moved) => {
        if (!moved) editor.setRange(null);
        else if (editor.range) editor.go(editor.range.from, true);
      },
      false,
      () => (editor.range = before),
    );
  }
  const sayRange = (x: number) => (note = editor.range && { text: clockLabel(editor.range.to - editor.range.from, 0.01), x, y: RULER + 18 });

  function resizeRange(event: PointerEvent, side: "from" | "to") {
    const before = editor.range!;
    const fixed = side === "from" ? before.to : before.from;
    drag(
      event,
      (x) => {
        const at = snap(Math.min(editor.length, Math.max(0, timeAt(x))));
        editor.range = { ...before, from: Math.min(at, fixed), to: Math.max(at, fixed) };
        sayRange(x);
      },
      () => editor.setRange(editor.range),
      false,
      () => (editor.range = before),
    );
  }

  function moveMarker(event: PointerEvent, from: number) {
    const { markers } = editor.project!;
    const index = markers.findIndex((marker) => marker.at === from);
    drag(
      event,
      (x) => {
        const at = snap(Math.max(0, timeAt(x)));
        editor.preview({ ...editor.base, markers: markers.with(index, { ...markers[index], at }).sort((a, b) => a.at - b.at) });
        editor.peek = at;
      },
      (_x, _y, moved) => (moved ? editor.settle() : editor.go(from, true)),
      false,
      () => editor.settle(false),
    );
  }

  /** The clips whose edge is moved: this one, and what is linked to it and ends at the same moment. */
  function withEdge(clip: edit.AnyClip, side: "start" | "end", alone: boolean): Set<Id> {
    if (alone) return new Set([clip.id]);
    const edge = (one: edit.AnyClip) => (side === "start" ? one.start : edit.endOf(one));
    const group = edit.withLinked(editor.project!, [clip.id]);
    return new Set(edit.clipsOf(editor.project!).filter((one) => group.has(one.id) && Math.abs(edge(one) - edge(clip)) < 0.02).map((one) => one.id));
  }

  function trimClip(event: PointerEvent, clip: edit.AnyClip, side: "start" | "end") {
    if (!editor.clips.has(clip.id)) editor.select([clip.id], { alone: event.altKey });
    const ids = withEdge(clip, side, event.altKey);
    const base = editor.base;
    const edge = side === "start" ? clip.start : edit.endOf(clip);
    const grabbed = timeAt(place(event)[0]) - edge;
    // The clip on the other side of the cut, for moving only the cut.
    const lane = lanes.find((lane) => (lane.track.clips as edit.AnyClip[]).some((one) => one.id === clip.id))!;
    const next = (lane.track.clips as edit.AnyClip[]).find((one) => Math.abs((side === "start" ? edit.endOf(one) : one.start) - edge) < 0.002 && one.id !== clip.id);
    drag(
      event,
      (x, y, now) => {
        const by = snap(Math.max(0, timeAt(x) - grabbed), ids) - edge;
        let result: { project: Project; by: number };
        if (now.shiftKey && next) {
          const others = withEdge(next, side === "start" ? "end" : "start", now.altKey);
          result = side === "start" ? edit.roll(base, others, ids, by, editor.durationOf) : edit.roll(base, ids, others, by, editor.durationOf);
        } else {
          const closes = editor.isMagnetic(ids) !== (now.ctrlKey || now.metaKey);
          result = (closes ? edit.rippleTrim : edit.trimBy)(base, ids, side, by, editor.durationOf);
        }
        if (Math.abs(result.by - by) > 1e-4) guide = null;
        editor.preview(result.project);
        const shown = edit.clipsOf(result.project).find((one) => one.id === clip.id);
        if (!shown) return;
        // The first or the last picture that is left.
        editor.peek = side === "start" ? shown.start : Math.max(shown.start, edit.endOf(shown) - 1 / editor.fps);
        note = { text: `${clockLabel(shown.length, 0.01)}  ${result.by >= 0 ? "+" : "−"}${Math.abs(result.by).toFixed(2)}`, x, y: Math.max(RULER + 14, y - 24) };
      },
      (_x, _y, moved) => {
        if (!moved) return;
        editor.preview(edit.settle(editor.project!, ids, editor.makeSoundTrack));
        editor.settle();
      },
      false,
      () => editor.settle(false),
    );
  }

  function slipClip(event: PointerEvent, clip: edit.AnyClip) {
    const base = editor.base;
    const ids = editor.clips;
    const from = timeAt(place(event)[0]);
    cursorStyle = "col-resize";
    drag(
      event,
      (x, y) => {
        const by = from - timeAt(x);
        editor.preview(edit.mapClips(base, ids, (one) => edit.slip(one, by, editor.durationOf(one))));
        const shown = edit.clipsOf(editor.project!).find((one) => one.id === clip.id)!;
        editor.peek = clip.start;
        note = { text: t("editor.slipped", { from: clockLabel(shown.from, 0.01), to: clockLabel(edit.stretchOf(shown)[1], 0.01) }), x, y: Math.max(RULER + 14, y - 24) };
      },
      (_x, _y, moved) => (moved ? editor.settle() : editor.select([clip.id], { alone: true })),
      false,
      () => editor.settle(false),
    );
  }

  function stretchJoint(event: PointerEvent, clip: PictureClip, side: Joint["side"]) {
    editor.select([clip.id]);
    editor.joint = { clip: clip.id, side };
    editor.tab = "picture";
    const base = editor.base;
    const by = clip[side]!;
    drag(
      event,
      (x, y) => {
        const inside = side === "enter" ? timeAt(x) - clip.start : edit.endOf(clip) - timeAt(x);
        const length = edit.whole(Math.min(clip.length, Math.max(0.05, inside)));
        editor.preview(edit.mapClips(base, new Set([clip.id]), (one) => ({ ...one, [side]: { ...by, length } })), true);
        note = { text: t("unit.s", { n: length.toFixed(2) }), x, y: Math.max(RULER + 14, y - 24) };
      },
      (_x, _y, moved) => moved && editor.settle(),
      false,
      () => editor.settle(false),
    );
  }

  /** Every key at this moment moves, because they were set together. */
  function moveKey(event: PointerEvent, clip: PictureClip, from: number) {
    const base = editor.base;
    drag(
      event,
      (x) => {
        const at = edit.whole(Math.min(clip.length, Math.max(0, snap(Math.max(0, timeAt(x)), new Set([clip.id])) - clip.start)));
        editor.preview(edit.mapClips(base, new Set([clip.id]), (one) => (edit.isPicture(one) ? (edit.mapAnimated(one, (animated) => (animated.keys.length ? { ...animated, keys: animated.keys.map((key) => (Math.abs(key.at - from) < 0.005 ? { ...key, at } : key)).sort((a, b) => a.at - b.at) } : animated)) as typeof one) : one)), true);
        editor.peek = clip.start + at;
      },
      (_x, _y, moved) => {
        if (moved) editor.settle();
        else editor.go(clip.start + from, true);
      },
      false,
      () => editor.settle(false),
    );
  }

  function fade(event: PointerEvent, clip: SoundClip, which: "fadeIn" | "fadeOut") {
    if (!editor.clips.has(clip.id)) editor.select([clip.id]);
    const base = editor.base;
    drag(
      event,
      (x, y) => {
        const inside = which === "fadeIn" ? timeAt(x) - clip.start : edit.endOf(clip) - timeAt(x);
        const length = edit.whole(Math.min(clip.length - (which === "fadeIn" ? clip.fadeOut : clip.fadeIn), Math.max(0, inside)));
        const value = length < 4 / view.scale ? 0 : length;
        editor.preview(edit.mapClips(base, new Set([clip.id]), (old) => ({ ...old, [which]: value })), true);
        note = { text: t("unit.s", { n: value.toFixed(2) }), x, y: Math.max(RULER + 14, y - 24) };
      },
      (_x, _y, moved) => moved && editor.settle(),
      false,
      () => editor.settle(false),
    );
  }

  function movePoint(event: PointerEvent, clip: SoundClip, index: number, lane: Lane) {
    const base = editor.project!;
    if (!editor.clips.has(clip.id)) editor.select([clip.id]);
    const before = clip.points[index - 1]?.[0] ?? 0;
    const after = clip.points[index + 1]?.[0] ?? clip.length;
    drag(
      event,
      (x, y) => {
        const at = edit.whole(Math.min(after, Math.max(before, timeAt(x) - clip.start)));
        const level = levelFromY(y - yOf(lane), lane.height);
        editor.preview(edit.mapClips(base, new Set([clip.id]), (old) => ({ ...old, points: clip.points.with(index, [at, level]) })), true);
        note = { text: `${Math.round(level * 100)}%`, x, y: Math.max(RULER + 14, y - 24) };
      },
      () => editor.settle(),
      false,
      () => editor.settle(false),
    );
  }

  function moveClips(event: PointerEvent, clip: edit.AnyClip, home: Lane) {
    const add = event.ctrlKey || event.metaKey || event.shiftKey;
    const alone = event.altKey;
    const wasChosen = editor.clips.has(clip.id);
    if (!wasChosen && !add) editor.select([clip.id], { alone });
    cursorStyle = "grabbing";
    const base = editor.base;
    const ids = wasChosen || !add ? editor.clips : edit.withLinked(base, [clip.id]);
    const isPicture = edit.isPicture(clip);
    const { side } = home;
    const ground = editor.ground?.id ?? null;
    const onGround = isPicture && home.track.id === ground;
    const mine = (base[side] as edit.AnyTrack[]).flatMap((track, index) => ((track.clips as edit.AnyClip[]).some((one) => ids.has(one.id)) ? [index] : []));
    const taken = edit.clipsOf(base).filter((one) => ids.has(one.id));
    const first = Math.min(...taken.map((one) => one.start));
    const grabbed = timeAt(place(event)[0]) - clip.start;
    const beats = !isPicture ? pulse.of(clip.media) : null;
    const handles = [0, clip.length, (beats && !isPicture && firstBeatIn(clip, beats)) || 0];
    const fresh = side === "pictures" ? edit.newPictureTrack() : editor.makeSoundTrack();
    /** What is left when they are lifted, with a gap or without one. */
    const rest = edit.mapTracks(base, (track, side) => (side === "sounds" ? edit.withClips(track, (clips) => edit.unblend(clips as unknown as SoundClip[], ids) as unknown as typeof clips) : track));
    drag(
      event,
      (x, y) => {
        lifted = ids;
        const under = laneUnder(y);
        const count = base[side].length;
        let to = under === "above" ? (side === "pictures" ? count : 0) : under === "below" ? (side === "sounds" ? count : 0) : under && under.side === side ? under.index : side === "pictures" ? 0 : under ? 0 : home.index;
        // The new track that is only there while dragging is above or below the others.
        to = Math.min(count, to);
        if (to < count && edit.isLocked(base[side][to])) to = home.index;
        const down = Math.min(count - Math.max(...mine), Math.max(-Math.min(...mine), to - home.index));
        const target = home.index + down;

        if (isPicture && editor.magnet && target === 0 && (onGround || (editor.ground?.clips.length ?? 0) > 0)) {
          guide = null;
          return editor.preview(edit.reorder(base, ids, ground!, timeAt(x)));
        }
        const wanted = Math.max(clip.start - first, timeAt(x) - grabbed);
        // The start, the end or a beat, whichever is closest to something.
        let nearest: { start: number; mark: number } | null = null;
        for (const inside of handles) {
          const start = snap(wanted + inside, ids) - inside;
          if (guide !== null && (!nearest || Math.abs(start - wanted) < Math.abs(nearest.start - wanted))) nearest = { start, mark: guide };
        }
        guide = nearest?.mark ?? null;
        const by = Math.max(-first, (nearest?.start ?? edit.whole(wanted)) - clip.start);
        const left = edit.remove(rest, ids, onGround && editor.magnet);
        const put = <T extends edit.AnyTrack>(tracks: T[], kind: edit.Side): T[] => {
          const shift = kind === side ? down : 0;
          const all = kind === side && target === count ? [...tracks, fresh as T] : tracks;
          return all.map((track, index) => {
            const from = rest[kind][index - shift] as edit.AnyTrack | undefined;
            const moved = ((from?.clips ?? []) as edit.AnyClip[]).filter((one) => ids.has(one.id)).map((one) => ({ ...one, start: Math.max(0, edit.whole(one.start + by)) }));
            return moved.length ? ({ ...track, clips: [...(track.clips as edit.AnyClip[]), ...moved] } as T) : track;
          });
        };
        editor.preview({ ...left, pictures: put(left.pictures, "pictures"), sounds: put(left.sounds, "sounds") });
      },
      (_x, _y, moved) => {
        cursorStyle = "grab";
        if (!moved) {
          if (add) return editor.toggle(clip.id, alone);
          return editor.select([clip.id], { alone });
        }
        editor.preview(tidied(edit.settle(editor.project!, ids, editor.makeSoundTrack)));
        editor.settle();
      },
      false,
      () => editor.settle(false),
    );
  }

  /** Tracks above the main one that a drag has emptied are of no use to anybody. */
  function tidied(project: Project): Project {
    const had = new Set(editor.base.pictures.filter((track) => track.clips.length).map((track) => track.id));
    const pictures = project.pictures.filter((track, index) => !index || track.clips.length || !had.has(track.id) || track.name);
    return pictures.length === project.pictures.length ? project : { ...project, pictures };
  }

  function twice(event: MouseEvent) {
    const hit = hitAt(...place(event));
    if (hit.kind === "point") {
      editor.commit(edit.mapClips(editor.project!, new Set([hit.clip.id]), (clip) => ({ ...clip, points: hit.clip.points.toSpliced(hit.index, 1) })));
    } else if (hit.kind === "body" && edit.isPicture(hit.clip) && hit.clip.content.type === "text") {
      if (editor.now < hit.clip.start || editor.now >= edit.endOf(hit.clip)) editor.go(hit.clip.start + Math.min(1, hit.clip.length / 2));
      editor.typing = hit.clip.id;
    }
  }

  function context(event: MouseEvent) {
    const [x, y] = place(event);
    const hit = hitAt(x, y);
    if (!editor.project) return;
    const clip = "clip" in hit ? hit.clip : null;
    if (clip && !editor.clips.has(clip.id)) editor.select([clip.id], { alone: event.altKey });
    else if (!clip && hit.kind !== "ruler") editor.select([]);
    openContextMenu(event, () => menu(edit.whole(Math.max(0, timeAt(x))), clip));
  }

  // Scrolling -----------------------------------------------------------------------------------------

  /** Moves up and down. A wheel does it in jumps, which are smoothed. */
  let goal = 0;
  let sliding = () => {};
  function slide(by: number, smooth: boolean) {
    sliding();
    goal = Math.min(deepest, Math.max(0, (smooth ? goal : top) + by));
    if (!smooth || isStill()) return void (top = goal);
    sliding = animate((passed) => {
      top += (goal - top) * (1 - Math.exp(-passed / 65));
      if (Math.abs(goal - top) > 0.3) return true;
      top = goal;
      return false;
    });
  }

  function wheel(event: WheelEvent) {
    event.preventDefault();
    const by = event.deltaMode === 1 ? 30 : 1;
    // A wheel jumps, while a touchpad sends many small steps and slows down by itself.
    const jumps = event.deltaMode !== 0 || (!event.deltaX && Math.abs(event.deltaY) >= 60);
    if (event.ctrlKey || event.metaKey) return view.zoom(Math.exp((-event.deltaY * by) / 420), place(event)[0], jumps);
    const sideways = event.shiftKey ? event.deltaY + event.deltaX : event.deltaX;
    if (sideways) view.push(sideways * by, jumps);
    if (event.shiftKey || !event.deltaY) return;
    // Where there is nothing below, the wheel moves through time instead.
    if (deepest) slide(event.deltaY * by, jumps);
    else view.push(event.deltaY * by, jumps);
  }

  function size(node: HTMLElement) {
    const watcher = new ResizeObserver(() => {
      [view.width, view.height] = [node.clientWidth, node.clientHeight];
      if (view.whole) view.fit();
      // Still in this frame, so that nothing flickers while a panel slides.
      flushSync();
      paintNow(scene);
      paintNow(marks);
    });
    watcher.observe(node);
    return () => watcher.disconnect();
  }

  // Things from the side panel or from another program ------------------------------------------------

  type Boxed = Landing & { box: { x: number; y: number; w: number; h: number } | null };

  /** Where what is carried would land. */
  const landing = $derived.by((): Boxed | null => {
    const { carried, project } = editor;
    if (!carried || !over || !project) return null;
    const box = over.getBoundingClientRect();
    const [x, y] = [carried.x - box.left, carried.y - box.top];
    if (x < -170 || y < 0 || x > box.width || y > box.height) return null;
    const under = laneUnder(Math.max(RULER + 1, y));
    const lane = under && typeof under === "object" ? under : null;
    const at = Math.max(0, timeAt(Math.max(0, x)));
    const plain = { clip: null, end: "enter" as const, cut: null, box: null };

    if (carried.as === "effect" || carried.as === "transition") {
      const target = lane?.side === "pictures" ? lane : lanes.find((one) => one.side === "pictures" && one.index === 0);
      if (!target) return null;
      const clips = target.track.clips as PictureClip[];
      const inside = clips.find((clip) => at >= clip.start && at < edit.endOf(clip)) ?? clips.reduce<PictureClip | null>((best, clip) => (!best || Math.abs(clip.start - at) < Math.abs(best.start - at) ? clip : best), null);
      if (!inside) return null;
      if (carried.as === "effect") return { ...plain, at, track: target.track.id, side: "pictures", clip: inside.id, box: { x: xOf(inside.start), y: yOf(target), w: inside.length * view.scale, h: target.height } };
      // The closer end. The end of one clip is the start of the next, if they touch.
      const end = edit.endOf(inside);
      const later = clips.find((clip) => Math.abs(clip.start - end) < 0.01 && clip !== inside);
      const isStart = at - inside.start < end - at;
      const [clip, side] = isStart ? [inside, "enter" as const] : later ? [later, "enter" as const] : [inside, "leave" as const];
      return { ...plain, at, track: target.track.id, side: "pictures", clip: clip.id, end: side, cut: side === "enter" ? clip.start : edit.endOf(clip) };
    }

    const side: edit.Side = carried.as === "sound" ? "sounds" : "pictures";
    const own = lane?.side === side && !edit.isLocked(lane.track) ? lane : null;
    const isNew = side === "pictures" ? under === "above" : under === "below";
    const home = own ?? (isNew ? null : lanes.find((one) => one.side === side && one.index === 0) ?? null);
    const width = Math.max(28, (carried.duration ?? 5) * view.scale);
    const start = at;
    const cuts = home ? [(home.track.clips as edit.AnyClip[])[0]?.start ?? 0, ...(home.track.clips as edit.AnyClip[]).map(edit.endOf)] : [];
    const isBetween = home && side === "pictures" && home.index === 0 && editor.magnet && carried.as !== "picture" && home.track.clips.length > 0;
    if (isBetween) {
      const cut = cuts.reduce((best, one) => (Math.abs(one - at) < Math.abs(best - at) ? one : best));
      return { ...plain, at: cut, track: home.track.id, side, cut };
    }
    const first = lanes[0];
    const last = lanes.at(-1);
    const y0 = home ? yOf(home) : side === "pictures" ? (first ? yOf(first) - 9 : RULER + 12) : last ? yOf(last) + last.height + 4 : RULER + 12;
    return { ...plain, at: start, track: home?.track.id ?? null, side, box: { x: xOf(start), y: y0, w: width, h: home?.height ?? (first ? 8 : 60) } };
  });

  /** For whoever ends the carrying. */
  ui.target = () => {
    if (!landing) return null;
    if (landing.cut !== null || landing.clip) return landing;
    const at = snap(landing.at);
    guide = null;
    return { ...landing, at };
  };

  /** Where a clip is on the screen, for the tour. */
  export function boxOf(id: Id): DOMRect | null {
    const index = lanes.findIndex((lane) => (lane.track.clips as edit.AnyClip[]).some((clip) => clip.id === id));
    if (index < 0 || !over) return null;
    const clip = rows[index].find((clip) => clip.id === id)!;
    const box = over.getBoundingClientRect();
    const [left, right] = [Math.max(0, xOf(clip.start)), Math.min(view.width, xOf(edit.endOf(clip)))];
    return new DOMRect(box.left + left, box.top + yOf(lanes[index]), Math.max(20, right - left), lanes[index].height);
  }

  const trackMenu = (): MenuItem[] => [
    { label: t("editor.addPictureTrack"), icon: "recording", run: () => editor.addTrack("pictures") },
    { label: t("editor.addSoundTrack"), icon: "music", run: () => editor.addTrack("sounds") },
  ];
</script>

<div class="timeline" dir="ltr">
  <div class="body">
    <div class="heads" onwheel={wheel}>
      <div class="corner" style:height="{RULER}px">
        <button class="add" aria-label={t("editor.addTrack")} {@attach tip(t("editor.addTrack"))} onclick={(event) => openMenu(event, trackMenu)}><Icon name="plus" size={15} /></button>
      </div>
      <div class="view">
        <div class="list" style:transform="translateY({-top}px)">
          {#each lanes as lane (lane.track.id)}<TrackHead {lane} />{/each}
        </div>
      </div>
    </div>
    <div class="lanes" id="lanes" data-tour="timeline" {@attach size}>
      <canvas bind:this={canvas} aria-hidden="true"></canvas>
      <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role -->
      <canvas
        bind:this={over}
        role="application"
        aria-label={t("editor.timeline")}
        style:cursor={cursorStyle}
        onpointerdown={down}
        onpointermove={hover}
        onpointerleave={() => ((hovered = null), (editor.pointed = null))}
        onmousedown={(event) => event.button === 1 && event.preventDefault()}
        ondblclick={twice}
        oncontextmenu={context}
        onwheel={wheel}
      ></canvas>
      {#each editor.coming as one (one.id)}
        {const lane = $derived(laneOf(lanes, one.track) ?? lanes.find((lane) => lane.side === one.side && lane.index === 0))}
        <div class="coming" style:transform="translate({xOf(one.at)}px, {lane ? yOf(lane) : RULER + 12}px)" style:width="{Math.max(46, one.duration * view.scale)}px" style:height="{lane?.height ?? 56}px"><span class="cut">{one.title || t("editor.adding")}</span></div>
      {/each}
      <Cursor />
    </div>
  </div>
  <Overview onwheel={wheel} />
</div>

<style>
  .timeline {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .heads {
    flex: none;
    display: flex;
    flex-direction: column;
    width: 132px;
  }
  .corner {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-inline-end: 8px;
  }
  .add {
    display: grid;
    place-items: center;
    width: 24px;
    height: 22px;
    border-radius: var(--r1);
    color: var(--faint);
  }
  .add:hover {
    background: var(--raised);
    color: var(--text);
  }
  .view {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .lanes {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }
  canvas {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
    touch-action: none;
  }
  .coming {
    position: absolute;
    top: 0;
    left: 0;
    display: flex;
    align-items: center;
    padding: 0 10px;
    border-radius: var(--r1);
    background: var(--raised);
    box-shadow: inset 0 0 0 1px var(--edge);
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    pointer-events: none;
  }
  .coming::before {
    content: "";
    position: absolute;
    inset: 0 auto 0 0;
    width: 90px;
    background: linear-gradient(to right, transparent, var(--hover), transparent);
    animation: pass 1.4s linear infinite;
  }
  .coming span {
    position: relative;
  }
  @keyframes pass {
    from {
      transform: translateX(-90px);
    }
    to {
      transform: translateX(900px);
    }
  }
</style>
