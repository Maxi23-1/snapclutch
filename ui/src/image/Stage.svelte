<script lang="ts">
  // The picture itself, what is drawn on it with the pointer, and the handles over it.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { openContextMenu } from "../lib/menu.svelte";
  import { fontOf } from "../editor/text";
  import { menuItems } from "./commands";
  import { fitted, layoutOf, paddingOf, contentOf } from "./draw";
  import { ready } from "../editor/fonts";
  import { drawFramed } from "./frame";
  import * as geometry from "./geometry";
  import type { Grip, Guides, Rect } from "./geometry";
  import { type Bubble, type Hole, type Item, type Line, type Magnifier, type Point, type Polygon, type Text } from "./sheet";
  import { studio } from "./studio.svelte";
  import { isDrawing, sampleOf, type Drawing } from "./styles";
  import { drawStroke, ruled, Tracer } from "./strokes";

  let room = $state<HTMLElement | null>(null);
  let paper = $state<HTMLCanvasElement | null>(null);
  let lines = $state.raw<Guides>(geometry.NO_GUIDES);
  /** A number next to the pointer while something is changed. */
  let note = $state.raw<{ text: string; x: number; y: number } | null>(null);
  let marquee = $state.raw<Rect | null>(null);
  /** Corners of a polygon or lasso that is being drawn, and where the next one would be. */
  let trail = $state.raw<Point[]>([]);
  let ahead = $state.raw<Point | null>(null);
  let pointer = $state.raw<Point | null>(null);
  let hovered = $state.raw<string | null>(null);
  let space = $state(false);
  let panning = $state(false);
  let picking = $state<string | null>(null);
  let acting = $state(false);

  const { compositor } = studio;
  const sheet = $derived(studio.sheet!);
  const scale = $derived(studio.view.zoom / devicePixelRatio);
  /** From the picture to the room. */
  const at = ([x, y]: Point): Point => [studio.view.x + x * scale, studio.view.y + y * scale];
  const near = $derived(7 / scale);

  // Drawing ----------------------------------------------------------------------------------------------

  let frame = 0;
  /** A stroke that is still growing, over everything else. */
  let live: { canvas: OffscreenCanvas; item: Extract<Item, { kind: "stroke" }>; drawn: number; tracer: Tracer } | null = null;
  const ask = () => (frame ||= requestAnimationFrame(show));

  /** Without the text that is being typed, because the field shows it. */
  const shown = $derived.by(() => {
    const { sheet, typing } = studio;
    return sheet && typing ? { ...sheet, items: sheet.items.map((item) => (item.id !== typing ? item : item.kind === "bubble" ? { ...item, text: "" } : { ...item, hidden: true })) } : sheet;
  });

  let tile: CanvasPattern | null = null;
  function checks(pen: CanvasRenderingContext2D) {
    if (tile) return tile;
    const small = new OffscreenCanvas(16, 16);
    const own = small.getContext("2d")!;
    own.fillStyle = "#ffffff";
    own.fillRect(0, 0, 16, 16);
    own.fillStyle = "#dcdfe2";
    own.fillRect(0, 0, 8, 8);
    own.fillRect(8, 8, 8, 8);
    return (tile = pen.createPattern(small, "repeat"));
  }

  function show() {
    frame = 0;
    const [node, now] = [paper, shown];
    if (!node || !now) return;
    compositor.update(now);
    const pen = node.getContext("2d", { alpha: true })!;
    const { x, y, zoom } = studio.view;
    const [dx, dy] = [Math.round(x * devicePixelRatio), Math.round(y * devicePixelRatio)];
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.clearRect(0, 0, node.width, node.height);
    const seeThrough = !now.background && !(now.items[0]?.kind === "picture" && now.items[0].locked && !now.items[0].cuts.length && !now.items[0].holes.length && now.items[0].width >= now.width && now.items[0].height >= now.height && !now.items[0].hidden);
    // Large single pixels should be sharp. In between they would be uneven.
    pen.imageSmoothingEnabled = zoom < 2 && zoom !== 1;
    pen.imageSmoothingQuality = "medium";
    pen.setTransform(zoom, 0, 0, zoom, dx, dy);
    drawFramed(pen, now.frame, now.width, now.height, zoom, () => {
      if (seeThrough) {
        pen.save();
        pen.scale(1 / zoom, 1 / zoom);
        pen.fillStyle = checks(pen)!;
        pen.fillRect(0, 0, now.width * zoom, now.height * zoom);
        pen.restore();
      }
      pen.drawImage(compositor.canvas, 0, 0);
      if (live) {
        pen.save();
        pen.globalAlpha = live.item.opacity;
        pen.globalCompositeOperation = live.item.blend === "multiply" ? "multiply" : "source-over";
        pen.drawImage(live.canvas, 0, 0);
        pen.restore();
      }
    });
    if (zoom >= 10) grid(pen, dx, dy, zoom, now.width, now.height);
  }
  function grid(pen: CanvasRenderingContext2D, dx: number, dy: number, zoom: number, width: number, height: number) {
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.strokeStyle = "rgb(128 128 128 / 0.35)";
    pen.lineWidth = 1;
    pen.beginPath();
    const [right, bottom] = [Math.min(pen.canvas.width, dx + width * zoom), Math.min(pen.canvas.height, dy + height * zoom)];
    for (let x = Math.max(0, Math.ceil(-dx / zoom)); x <= width && dx + x * zoom <= right; x++) pen.moveTo(Math.round(dx + x * zoom) + 0.5, Math.max(0, dy)), pen.lineTo(Math.round(dx + x * zoom) + 0.5, bottom);
    for (let y = Math.max(0, Math.ceil(-dy / zoom)); y <= height && dy + y * zoom <= bottom; y++) pen.moveTo(Math.max(0, dx), Math.round(dy + y * zoom) + 0.5), pen.lineTo(right, Math.round(dy + y * zoom) + 0.5);
    pen.stroke();
  }

  $effect(() => {
    void [shown, studio.view, studio.room, studio.paints, paper];
    ask();
  });
  // Letters are drawn anew as soon as their font is there.
  $effect(() => {
    for (const item of studio.items) if ("font" in item) ready(item.font, () => (compositor.forget(), ask()));
  });

  onMount(() => {
    const watcher = new ResizeObserver(() => {
      if (!room || !paper) return;
      const [width, height] = [room.clientWidth, room.clientHeight];
      const first = !studio.room.width;
      const centred = Math.abs(studio.view.x * 2 + sheet.width * scale - studio.room.width) < 40;
      [paper.width, paper.height] = [Math.round(width * devicePixelRatio), Math.round(height * devicePixelRatio)];
      studio.room = { width, height };
      if (first || centred) studio.fit();
      show();
    });
    watcher.observe(room!);
    return () => {
      watcher.disconnect();
      cancelAnimationFrame(frame);
    };
  });

  // The pointer ------------------------------------------------------------------------------------------

  const pointAt = (event: { clientX: number; clientY: number }): Point => {
    const box = room!.getBoundingClientRect();
    return [(event.clientX - box.left - studio.view.x) / scale, (event.clientY - box.top - studio.view.y) / scale];
  };
  const say = (event: PointerEvent, text: string) => {
    const box = room!.getBoundingClientRect();
    note = { text, x: event.clientX - box.left + 16, y: event.clientY - box.top + 18 };
  };

  /** Follows the pointer until it is let go. Escape takes everything back. */
  function drag(event: PointerEvent, move: (point: Point, event: PointerEvent) => void, end?: (moved: boolean, keep: boolean) => void) {
    event.preventDefault();
    room!.setPointerCapture(event.pointerId);
    acting = true;
    const { pointerId: pointer, clientX: fromX, clientY: fromY } = event;
    let moved = false;
    const onmove = (event: PointerEvent) => {
      if (!moved && Math.hypot(event.clientX - fromX, event.clientY - fromY) < 3) return;
      moved = true;
      move(pointAt(event), event);
    };
    const stop = (keep: boolean) => {
      room!.removeEventListener("pointermove", onmove);
      room!.removeEventListener("lostpointercapture", onlost);
      removeEventListener("keydown", onkey, true);
      acting = false;
      lines = geometry.NO_GUIDES;
      note = null;
      if (end) end(moved, keep);
      else studio.settle(keep);
      setTimeout(() => !acting && compositor.rest(), 4000);
    };
    const onlost = () => stop(true);
    const onkey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      stop(false);
      if (room!.hasPointerCapture(pointer)) room!.releasePointerCapture(pointer);
    };
    room!.addEventListener("pointermove", onmove);
    room!.addEventListener("lostpointercapture", onlost);
    addEventListener("keydown", onkey, true);
  }

  const snaps = (event: PointerEvent) => studio.options.snapping && !event.ctrlKey && !event.metaKey;
  const whole = ([x, y]: Point): Point => [Math.round(x), Math.round(y)];

  function press(event: PointerEvent) {
    if (!studio.sheet || (event.target as Element).closest("textarea")) return;
    // The field for typing ends first.
    if (studio.typing) (document.activeElement as HTMLElement | null)?.blur();
    if (event.button === 1 || (event.button === 0 && space)) return pan(event);
    if (event.button !== 0) return;
    const point = pointAt(event);
    const { tool } = studio;
    if (tool === "select") return choose(event, point);
    if (tool === "area") return markArea(event, point);
    if (tool === "lasso") return lasso(event, point);
    if (tool === "crop") return newCrop(event, point);
    if (tool === "eraser") return erase(event, point);
    if (tool === "picker") return pickColour(event);
    if (tool === "fill") return event.altKey ? pickColour(event) : studio.fill(point);
    if (tool === "cutout") return studio.cutOut(point);
    if (tool === "polygon") return corner(event, point);
    if (tool === "pen" || tool === "marker" || tool === "highlighter") return stroke(event, point, tool);
    if (isDrawing(tool)) return create(event, point, tool);
  }

  function pan(event: PointerEvent) {
    let [x, y] = [event.clientX, event.clientY];
    panning = true;
    drag(event, (_, now) => {
      studio.pan(now.clientX - x, now.clientY - y);
      [x, y] = [now.clientX, now.clientY];
    }, () => (panning = false));
  }

  function onwheel(event: WheelEvent) {
    event.preventDefault();
    const box = room!.getBoundingClientRect();
    if (event.shiftKey) return studio.pan(-(event.deltaY || event.deltaX), 0);
    // Two fingers on a touchpad come with parts of a pixel or go sideways. A wheel comes in steps.
    if (!event.ctrlKey && (event.deltaX !== 0 || !Number.isInteger(event.deltaY))) return studio.pan(-event.deltaX, -event.deltaY);
    studio.zoom(studio.view.zoom * Math.exp(-event.deltaY * (event.ctrlKey && !Number.isInteger(event.deltaY) ? 0.01 : 0.0018)), event.clientX - box.left, event.clientY - box.top);
  }

  // Choosing and moving ----------------------------------------------------------------------------------

  const free = (item: Item) => !item.locked;

  function choose(event: PointerEvent, point: Point) {
    const more = event.shiftKey;
    // What is chosen already is easier to take, also through an empty middle.
    const mine = !more && [...studio.picked].reverse().find((item) => free(item) && geometry.hits(item, point, near, studio.picked.length > 1));
    const under = geometry.itemAt(studio.items, point, near, free);
    const target = mine && (!under || studio.chosen.has(under.id) || !geometry.hits(under, point, near)) ? mine : under;
    if (!target) return frameUp(event, point, more);
    const was = studio.chosen.has(target.id);
    if (more) {
      const group = studio.withGroup([target.id]);
      studio.choose(was ? [...studio.chosen].filter((id) => !group.has(id)) : [...studio.chosen, ...group], true);
      if (was) return;
    } else if (!was) studio.choose([target.id], event.altKey);
    move(event, point, () => !more && was && studio.chosen.size > 1 && studio.choose([target.id]));
  }

  function frameUp(event: PointerEvent, from: Point, more: boolean) {
    const before = more ? [...studio.chosen] : [];
    drag(event, (point) => {
      marquee = geometry.between(from, point);
      studio.choose([...before, ...studio.items.filter((item) => free(item) && !item.hidden && geometry.touch(geometry.boxOf(item, 0.5), marquee!)).map((item) => item.id)]);
    }, (moved) => {
      marquee = null;
      if (!moved) studio.choose(before);
    });
  }

  function move(event: PointerEvent, from: Point, click?: () => void) {
    const starts = new Map(studio.picked.filter(free).map((item) => [item.id, item]));
    if (!starts.size) return;
    // With Alt a copy is taken along.
    let copied = !event.altKey;
    const box = [...starts.values()].map((item) => geometry.boxOf(item)).reduce((sum, one) => geometry.union(sum, one)!);
    const guides = geometry.targets(sheet, studio.chosen);
    drag(event, ([x, y], now) => {
      if (!copied) {
        copied = true;
        studio.duplicate();
        for (const [index, item] of studio.picked.entries()) starts.set(item.id, [...starts.values()][index]);
      }
      let [dx, dy] = [x - from[0], y - from[1]];
      if (now.shiftKey) Math.abs(dx) > Math.abs(dy) ? (dy = 0) : (dx = 0);
      if (snaps(now)) {
        const snapped = geometry.snapBox({ ...box, x: box.x + dx, y: box.y + dy }, guides, near);
        [dx, dy, lines] = [dx + snapped.x, dy + snapped.y, snapped.lines];
      } else lines = geometry.NO_GUIDES;
      [dx, dy] = whole([dx, dy]);
      studio.edit(starts.keys(), (item) => (studio.chosen.has(item.id) ? { ...item, x: starts.get(item.id)!.x + dx, y: starts.get(item.id)!.y + dy } : item), false);
      say(now, `${Math.round(box.x + dx)}, ${Math.round(box.y + dy)}`);
    }, (moved, keep) => {
      studio.settle(keep);
      if (!moved && keep) click?.();
    });
  }

  const box = $derived.by(() => {
    const picked = studio.picked;
    if (!picked.length) return null;
    if (picked.length === 1) return { ...picked[0], x: picked[0].x, y: picked[0].y };
    return { ...picked.map((item) => geometry.boxOf(item)).reduce((sum, one) => geometry.union(sum, one)!), turn: 0 };
  });
  const only = $derived(studio.only);
  const locked = $derived(studio.picked.some((item) => item.locked));
  /** Ends and corners of their own are clearer than a box. */
  const ends = $derived(only && (only.kind === "line" || only.kind === "polygon") ? geometry.pointsOf(only) : null);
  const keepsShape = (item: Item | null) => !!item && ["picture", "sticker", "step", "magnifier"].includes(item.kind);

  const GRIPS: { grip: Grip; name: string }[] = [
    { grip: [-1, -1], name: "nw" }, { grip: [0, -1], name: "n" }, { grip: [1, -1], name: "ne" }, { grip: [1, 0], name: "e" },
    { grip: [1, 1], name: "se" }, { grip: [0, 1], name: "s" }, { grip: [-1, 1], name: "sw" }, { grip: [-1, 0], name: "w" },
  ];
  const grips = $derived.by(() => {
    if (!box || ends || locked || studio.typing || studio.crop) return [];
    const [w, h] = [box.width * scale, box.height * scale];
    return GRIPS.filter(({ grip: [gx, gy] }) => {
      // The sides need room, and a text gets its height by itself.
      if (only?.kind === "text" && gx === 0) return false;
      if (gx === 0) return w > 42 && !(only?.kind === "step" || only?.kind === "magnifier" || only?.kind === "sticker");
      if (gy === 0) return h > 42 && !(only?.kind === "step" || only?.kind === "magnifier" || only?.kind === "sticker");
      return true;
    });
  });
  const CURSORS = ["ns-resize", "nesw-resize", "ew-resize", "nwse-resize"];
  const cursorOf = ([gx, gy]: Grip, turn: number) => CURSORS[(((Math.round((Math.atan2(gx, -gy) * 180) / Math.PI + turn) / 45) | 0) + 8) % 4];

  function resize(event: PointerEvent, grip: Grip) {
    if (event.button !== 0 || !box) return;
    event.stopPropagation();
    const start = { x: box.x, y: box.y, width: box.width, height: box.height, turn: box.turn };
    const starts = new Map(studio.picked.map((item) => [item.id, item]));
    const single = only;
    const guides = geometry.targets(sheet, studio.chosen);
    const held = geometry.turned([start.x + ((grip[0] + 1) / 2) * start.width, start.y + ((grip[1] + 1) / 2) * start.height], geometry.middle(start), start.turn);
    const first = pointAt(event);
    drag(event, ([x, y], now) => {
      let to: Point = [held[0] + x - first[0], held[1] + y - first[1]];
      const corners = grip[0] !== 0 && grip[1] !== 0;
      const isText = single?.kind === "text";
      // Pictures keep their shape, everything else is free, and Shift is for the other way.
      const keep = corners && (isText || starts.size > 1 || keepsShape(single) !== now.shiftKey);
      if (snaps(now) && !start.turn && !keep) {
        const snapped = geometry.snapPoint(to, { x: grip[0] ? guides.x : [], y: grip[1] ? guides.y : [] }, near);
        [to, lines] = [snapped.point, snapped.lines];
      } else lines = geometry.NO_GUIDES;
      const next = geometry.resized(start, grip, to, { keep, center: now.altKey });
      const size = start.turn ? next : { ...next, ...rounded(next) };
      studio.edit(starts.keys(), (now) => {
        const item = starts.get(now.id)!;
        if (!single) return geometry.carried(item, start, size);
        const place = { x: size.x, y: size.y, width: size.width, height: size.height };
        // The side of a text only moves its edge. A corner makes the letters larger.
        if (isText && !corners) return fitted({ ...item, ...place, height: item.height, loose: false } as Item);
        if (isText) return fitted({ ...item, ...place, letters: Math.max(4, (item as Text).letters * (size.width / start.width)) } as Item);
        const flips = { flipX: item.flipX !== next.mirrorX, flipY: item.flipY !== next.mirrorY };
        const even = keepsShape(item) || item.kind === "stroke" ? geometry.sized(item, item.kind === "stroke" || item.kind === "magnifier" ? Math.sqrt((size.width * size.height) / (start.width * start.height || 1)) : 1) : {};
        return { ...item, ...even, ...place, ...(item.kind === "bubble" ? {} : flips) } as Item;
      }, false);
      say(now, `${Math.round(size.width)} × ${Math.round(size.height)}`);
    });
  }
  const rounded = ({ x, y, width, height }: Rect): Rect => {
    const [left, top] = whole([x, y]);
    return { x: left, y: top, width: Math.max(1, Math.round(x + width) - left), height: Math.max(1, Math.round(y + height) - top) };
  };

  function turn(event: PointerEvent) {
    if (event.button !== 0 || !box) return;
    event.stopPropagation();
    const center = geometry.middle(box);
    const starts = new Map(studio.picked.map((item) => [item.id, item]));
    const angle = ([x, y]: Point) => (Math.atan2(y - center[1], x - center[0]) * 180) / Math.PI;
    const first = angle(pointAt(event));
    const own = only?.turn ?? 0;
    drag(event, (point, now) => {
      let by = angle(point) - first;
      const wanted = geometry.upright(own + by);
      const step = now.shiftKey ? 15 : 45;
      const straight = Math.round(wanted / step) * step;
      if (now.shiftKey || Math.abs(wanted - straight) < 2.5) by = straight - own;
      studio.edit(starts.keys(), (now) => {
        const item = starts.get(now.id)!;
        const [x, y] = geometry.turned(geometry.middle(item), center, by);
        return { ...item, x: x - item.width / 2, y: y - item.height / 2, turn: Math.round(geometry.upright(item.turn + by) * 10) / 10 };
      }, false);
      say(now, `${Math.round(geometry.upright(own + by))}°`);
    });
  }

  /** The end of a line or the corner of a polygon. */
  function pull(event: PointerEvent, index: number) {
    if (event.button !== 0 || !ends || !only) return;
    event.stopPropagation();
    const start = only as Line | Polygon;
    const points = ends;
    const guides = geometry.targets(sheet, studio.chosen);
    drag(event, (point, now) => {
      const other = points[index ? index - 1 : points.length - 1];
      let to = now.shiftKey ? geometry.straight(other, point) : point;
      if (snaps(now) && !now.shiftKey) {
        const snapped = geometry.snapPoint(to, guides, near);
        [to, lines] = [snapped.point, snapped.lines];
      } else lines = geometry.NO_GUIDES;
      studio.edit([start.id], () => ({ ...start, ...geometry.through<Line>(points.with(index, whole(to))) }) as Item, false);
      if (start.kind === "line") say(now, `${Math.round(Math.hypot(to[0] - other[0], to[1] - other[1]))} px`);
    });
  }
  function bend(event: PointerEvent) {
    if (event.button !== 0 || only?.kind !== "line" || !ends) return;
    event.stopPropagation();
    const [start, points] = [only, ends];
    drag(event, (point) => studio.edit([start.id], () => ({ ...start, ...geometry.through<Line>(points), bend: geometry.bendTo(points, point) }), false));
  }
  /** Where a bubble points, or what a glass shows. */
  const aim = $derived.by((): Point | null => {
    if (!only || locked) return null;
    if (only.kind === "bubble") return geometry.fromLocal(only, [only.tail[0] * only.width, only.tail[1] * only.height]);
    if (only.kind === "magnifier") return [only.x + only.width / 2 + only.from[0], only.y + only.height / 2 + only.from[1]];
    return null;
  });
  function point(event: PointerEvent) {
    if (event.button !== 0 || !only) return;
    event.stopPropagation();
    const start = only as Bubble | Magnifier;
    drag(event, (to) =>
      studio.edit([start.id], () => {
        if (start.kind === "magnifier") return { ...start, from: whole([to[0] - start.x - start.width / 2, to[1] - start.y - start.height / 2]) };
        const [x, y] = geometry.toLocal(start, to);
        return { ...start, tail: [x / start.width, y / start.height] };
      }, false),
    );
  }

  // Drawing something new --------------------------------------------------------------------------------

  function create(event: PointerEvent, from: Point, tool: Drawing) {
    const base = sampleOf(tool, studio.styles, studio.unit);
    const guides = geometry.targets(sheet, new Set());
    const start = snaps(event) && tool !== "arrow" && tool !== "line" ? geometry.snapPoint(from, guides, near).point : from;
    const id = crypto.randomUUID().slice(0, 13);
    const before = studio.items;
    const put = (item: Item, done = false) => studio.change({ ...studio.sheet!, items: [...before, { ...item, id }] }, done);
    const unit = studio.unit;
    const middled = (item: Item, [x, y]: Point): Item => ({ ...item, x: Math.round(x - item.width / 2), y: Math.round(y - item.height / 2) });

    if (tool === "step") {
      const step = middled({ ...base, number: studio.nextNumber() } as Item, from);
      put(step);
      return drag(event, (point) => put(middled(step, point)), (_, keep) => studio.settle(keep));
    }
    if (tool === "sticker") {
      put(middled(base, from));
      return drag(event, (point) => {
        const size = Math.max(16, Math.round(Math.hypot(point[0] - from[0], point[1] - from[1]) * 2));
        put(middled({ ...base, width: size, height: size }, from));
      }, (_, keep) => (studio.settle(keep), keep && finish(id)));
    }
    if (tool === "text") {
      return drag(event, (point) => (marquee = geometry.between(from, point)), (moved, keep) => {
        const area = marquee;
        marquee = null;
        if (!keep) return;
        // On something that is there already, it goes on with that.
        const there = !moved && (geometry.itemAt(studio.items, from, 0, (item) => free(item) && (item.kind === "text" || item.kind === "bubble")) as Text | null);
        if (there) return type(there.id);
        const wide = moved && area && area.width > (base as Text).letters * 2;
        const item = fitted({ ...base, x: Math.round(wide ? area.x : from[0]), y: Math.round((wide ? area.y : from[1]) - (wide ? 0 : (base as Text).letters * 0.6)), ...(wide ? { width: Math.round(area.width), loose: false } : {}) } as Text);
        put(item);
        type(id);
      });
    }
    if (tool === "arrow" || tool === "line") {
      return drag(event, (point, now) => {
        let to = now.shiftKey ? geometry.straight(from, point) : point;
        if (snaps(now) && !now.shiftKey && tool === "line") ({ point: to, lines } = geometry.snapPoint(to, guides, near));
        put({ ...base, ...geometry.through<Line>([whole(from), whole(to)]) } as Item);
        say(now, `${Math.round(Math.hypot(to[0] - from[0], to[1] - from[1]))} px`);
      }, (moved, keep) => (studio.settle(keep), moved && keep && finish(id)));
    }
    if (tool === "magnifier") {
      // It is put next to what it shows, on the side where there is room.
      const away = (item: Item): Point => {
        const far = item.width * 0.95;
        return [from[0] + far + item.width / 2 < sheet.width ? far : -far, from[1] - far * 0.45 - item.height / 2 > 0 ? -far * 0.45 : far * 0.45];
      };
      const glass = (width: number) => {
        const item = { ...base, width, height: width } as Magnifier;
        const [ax, ay] = whole(away(item));
        return { ...middled(item, [from[0] + ax, from[1] + ay]), from: [-ax, -ay] } as Magnifier;
      };
      put(glass(base.width));
      return drag(event, (point) => put(glass(Math.max(60, Math.round(Math.hypot(point[0] - from[0], point[1] - from[1]) * 2 * (base as Magnifier).zoom)))), (_, keep) => (studio.settle(keep), keep && finish(id)));
    }
    drag(event, (point, now) => {
      let to = point;
      if (snaps(now)) ({ point: to, lines } = geometry.snapPoint(point, guides, near));
      if (now.shiftKey) {
        const side = Math.max(Math.abs(to[0] - start[0]), Math.abs(to[1] - start[1]));
        to = [start[0] + Math.sign(to[0] - start[0] || 1) * side, start[1] + Math.sign(to[1] - start[1] || 1) * side];
      }
      let area = geometry.between(start, to);
      if (now.altKey) area = { x: start[0] - area.width, y: start[1] - area.height, width: area.width * 2, height: area.height * 2 };
      put({ ...base, ...rounded(area) } as Item);
      say(now, `${Math.round(area.width)} × ${Math.round(area.height)}`);
    }, (moved, keep) => {
      if (!keep) return studio.settle(false);
      if (!moved && tool === "bubble") {
        const [width, height] = [Math.round(280 * unit), Math.round(110 * unit)];
        put(middled({ ...base, width, height } as Item, from));
        moved = true;
      }
      if (!moved) return;
      if (tool === "bubble") return type(id);
      studio.settle();
      finish(id);
    });
  }
  /** What was just drawn can be changed at once, but the tool stays in the hand. */
  const finish = (id: string) => studio.choose([id], true);

  function stroke(event: PointerEvent, from: Point, tool: "pen" | "marker" | "highlighter") {
    let sample = sampleOf(tool, studio.styles, studio.unit) as Extract<Item, { kind: "stroke" }>;
    // Only on something as light as paper it looks right to darken. Everywhere else the colour lies on top.
    if (tool === "highlighter" && !isPaper(from, sample.size)) sample = { ...sample, blend: "normal", opacity: 0.45 };
    const byPen = event.pointerType === "pen";
    const tracer = new Tracer(sample.size, studio.options.calm, tool === "pen" && studio.options.varies);
    tracer.add(from, byPen ? event.pressure : null, event.timeStamp);
    live = { canvas: new OffscreenCanvas(sheet.width, sheet.height), item: sample, drawn: 0, tracer };
    let straight: number[] | null = null;
    let last = from;
    const paint = () => {
      if (!live) return;
      const pen = live.canvas.getContext("2d")!;
      const points = straight ?? tracer.points;
      pen.strokeStyle = pen.fillStyle = sample.color;
      const again = straight || tool !== "pen";
      if (again) pen.clearRect(0, 0, live.canvas.width, live.canvas.height);
      drawStroke(pen, tool, points, sample.size, [1, 1], again ? 0 : live.drawn);
      // The last piece changes with the next point.
      live.drawn = straight ? 0 : Math.max(0, points.length / 3 - 1);
      ask();
    };
    paint();
    const follow = (now: PointerEvent) => {
      // Every place that the mouse has been at, not only one for each picture on the screen.
      const all = now.getCoalescedEvents?.() ?? [];
      for (const one of all.length ? all : [now]) tracer.add((last = pointAt(one)), byPen ? one.pressure : null, one.timeStamp);
      straight = now.shiftKey ? ruled(from, geometry.straight(from, last)) : null;
      paint();
    };
    // From the first pixel on, because a dot of an i is a stroke too.
    room!.addEventListener("pointermove", follow);
    drag(event, () => {}, (_, keep) => {
      room!.removeEventListener("pointermove", follow);
      live = null;
      if (!straight) tracer.finish(last);
      const points = straight ?? tracer.points;
      if (!keep) return ask();
      const places: Point[] = Array.from({ length: points.length / 3 }, (_, at) => [points[at * 3], points[at * 3 + 1]]);
      const area = geometry.around(places);
      studio.add({ ...sample, ...area, id: crypto.randomUUID().slice(0, 13), natural: [area.width, area.height], points: points.map((value, at) => (at % 3 === 0 ? value - area.x : at % 3 === 1 ? value - area.y : value)) }, false);
    });
  }
  function isPaper([x, y]: Point, size: number): boolean {
    const small = new OffscreenCanvas(4, 4);
    const pen = small.getContext("2d", { willReadFrequently: true })!;
    pen.fillStyle = "#ffffff";
    pen.fillRect(0, 0, 4, 4);
    pen.drawImage(compositor.canvas, x - size * 1.5, y - size / 2, size * 3, size, 0, 0, 4, 4);
    const { data } = pen.getImageData(0, 0, 4, 4);
    // The least of the three colours is high only in something bright without much colour.
    let sum = 0;
    for (let at = 0; at < data.length; at += 4) sum += Math.min(data[at], data[at + 1], data[at + 2]);
    return sum / 16 > 175;
  }

  // Taking away ------------------------------------------------------------------------------------------

  function erase(event: PointerEvent, from: Point) {
    const size = studio.options.eraser * studio.unit;
    const usable = (item: Item) => !item.hidden && (studio.chosen.size ? studio.chosen.has(item.id) : !item.locked);
    if (studio.options.wholes) {
      const gone = new Set<string>();
      const take = (point: Point) => {
        const item = geometry.itemAt(studio.items, point, size / 4, (item) => usable(item) && !gone.has(item.id));
        if (!item) return;
        gone.add(item.id);
        studio.change({ ...studio.sheet!, items: studio.items.filter((one) => one.id !== item.id) }, false);
      };
      take(from);
      return drag(event, take);
    }
    const points: Point[] = [from];
    const touched = new Map<string, Item>();
    let drawn = 0;
    const rub = () => {
      const part = points.slice(Math.max(0, drawn - 1));
      drawn = points.length;
      const area = geometry.grown(geometry.around(part), size / 2);
      const mine = studio.items.filter((item) => usable(item) && geometry.touch(geometry.boxOf(item, "size" in item ? item.size : 0), area));
      mine.forEach((item) => touched.set(item.id, item));
      if (mine.length) compositor.erase(mine, part, size);
      ask();
    };
    rub();
    const follow = (now: PointerEvent) => {
      const all = now.getCoalescedEvents?.() ?? [];
      for (const one of all.length ? all : [now]) {
        const point = pointAt(one);
        const last = points.at(-1)!;
        if (Math.hypot(point[0] - last[0], point[1] - last[1]) > Math.max(0.7, size * 0.04)) points.push(point);
      }
      if (points.length > drawn) rub();
    };
    room!.addEventListener("pointermove", follow);
    drag(event, () => {}, (_, keep) => {
      room!.removeEventListener("pointermove", follow);
      if (!keep || !touched.size) {
        compositor.forget();
        return ask();
      }
      const hole = (item: Item): Hole => geometry.holeIn(item, points, size);
      studio.edit(touched.keys(), (item) => {
        const next = { ...item, holes: [...item.holes, hole(item)] };
        compositor.adopt(next);
        return next;
      });
    });
  }

  function pickColour(event: PointerEvent) {
    const before = studio.tool;
    const look = (now: { clientX: number; clientY: number }) => (picking = compositor.colourAt(...pointAt(now)));
    look(event);
    drag(event, (_, now) => look(now), (_, keep) => {
      if (keep && picking) {
        studio.used(picking);
        // Whatever is drawn next has it, whichever tool that is.
        if (studio.picked.length) studio.paint(picking);
        else {
          studio.set({ fill: picking });
          studio.styles = { ...studio.styles, ...Object.fromEntries((["pen", "marker", "arrow", "line", "text", "step"] as const).map((tool) => [tool, { ...studio.styles[tool], color: picking }])), ...Object.fromEntries((["rect", "ellipse", "polygon"] as const).map((tool) => [tool, { ...studio.styles[tool], stroke: picking }])) };
        }
      }
      picking = null;
      if (before === "picker" && keep && studio.returns) studio.use(studio.returns);
    });
  }

  // Marking a part ---------------------------------------------------------------------------------------

  const inArea = (point: Point) => !!studio.area && geometry.isInside(studio.area, point);

  function moveArea(event: PointerEvent, from: Point) {
    const start = studio.area!;
    let lifted = false;
    let origin: Item | null = null;
    drag(event, async ([x, y], now) => {
      const [dx, dy] = whole([x - from[0], y - from[1]]);
      if (!lifted) {
        lifted = true;
        await studio.lift(!now.altKey);
        origin = studio.only;
      }
      if (!origin) return;
      const { id, x: left, y: top } = origin;
      studio.edit([id], (item) => ({ ...item, x: left + dx, y: top + dy }), false);
    }, (moved, keep) => {
      studio.settle(keep);
      if (!moved && keep) studio.area = null;
      else if (!lifted) studio.area = start;
    });
  }
  function markArea(event: PointerEvent, from: Point) {
    if (inArea(from)) return moveArea(event, from);
    studio.area = null;
    const start: Point = [geometry.clamp(Math.round(from[0]), 0, sheet.width), geometry.clamp(Math.round(from[1]), 0, sheet.height)];
    drag(event, ([x, y], now) => {
      let to: Point = [geometry.clamp(Math.round(x), 0, sheet.width), geometry.clamp(Math.round(y), 0, sheet.height)];
      if (now.shiftKey) {
        const side = Math.min(Math.abs(to[0] - start[0]), Math.abs(to[1] - start[1]));
        to = [start[0] + Math.sign(to[0] - start[0]) * side, start[1] + Math.sign(to[1] - start[1]) * side];
      }
      const { x: left, y: top, width, height } = geometry.between(start, to);
      studio.area = width && height ? [[left, top], [left + width, top], [left + width, top + height], [left, top + height]] : null;
      say(now, `${width} × ${height}`);
    }, (_, keep) => !keep && (studio.area = null));
  }
  function lasso(event: PointerEvent, from: Point) {
    if (inArea(from)) return moveArea(event, from);
    studio.area = null;
    const points: Point[] = [from];
    drag(event, (point) => {
      const last = points.at(-1)!;
      if (Math.hypot(point[0] - last[0], point[1] - last[1]) * scale > 2) points.push([geometry.clamp(point[0], 0, sheet.width), geometry.clamp(point[1], 0, sheet.height)]);
      trail = [...points];
    }, (_, keep) => {
      trail = [];
      if (keep && points.length > 3) studio.area = points;
    });
  }

  function corner(event: PointerEvent, point: Point) {
    const [first] = trail;
    const to = whole(event.shiftKey && trail.length ? geometry.straight(trail.at(-1)!, point) : point);
    if (first && trail.length > 2 && Math.hypot(point[0] - first[0], point[1] - first[1]) * scale < 10) return closePolygon();
    trail = [...trail, to];
    ahead = to;
    event.preventDefault();
  }
  function closePolygon() {
    const points = trail.filter((point, at) => !at || Math.hypot(point[0] - trail[at - 1][0], point[1] - trail[at - 1][1]) > 1);
    trail = [];
    ahead = null;
    if (points.length < 3) return;
    const id = crypto.randomUUID().slice(0, 13);
    studio.add({ ...(sampleOf("polygon", studio.styles, studio.unit) as Polygon), ...geometry.through<Polygon>(points), id });
  }
  $effect(() => {
    if (studio.tool !== "polygon") {
      trail = [];
      ahead = null;
    }
  });

  // Cutting the picture ----------------------------------------------------------------------------------

  function clampCrop(rect: Rect): Rect {
    const [x, y] = [Math.round(rect.x), Math.round(rect.y)];
    return { x, y, width: Math.max(1, Math.round(rect.x + rect.width) - x), height: Math.max(1, Math.round(rect.y + rect.height) - y) };
  }
  function resizeCrop(event: PointerEvent, grip: Grip) {
    if (event.button !== 0 || !studio.crop) return;
    event.stopPropagation();
    const start = { ...studio.crop, turn: 0 };
    const guides = geometry.targets(sheet, new Set());
    drag(event, (point, now) => {
      let to = point;
      if (snaps(now)) ({ point: to } = geometry.snapPoint(point, guides, near));
      const { ratio } = studio;
      const base = ratio ? { ...start, height: start.width / ratio } : start;
      studio.crop = clampCrop(geometry.resized(ratio ? { ...base, y: start.y } : start, grip, to, { keep: !!ratio || now.shiftKey }));
      say(now, `${studio.crop.width} × ${studio.crop.height}`);
    }, (_, keep) => !keep && (studio.crop = start));
  }
  function newCrop(event: PointerEvent, from: Point) {
    const start = studio.crop;
    if (!start) return;
    const inside = from[0] > start.x && from[0] < geometry.right(start) && from[1] > start.y && from[1] < geometry.bottom(start);
    const isAll = start.x === 0 && start.y === 0 && start.width === sheet.width && start.height === sheet.height;
    drag(event, ([x, y], now) => {
      if (inside && !isAll) return void (studio.crop = clampCrop({ ...start, x: start.x + x - from[0], y: start.y + y - from[1] }));
      let area = geometry.between(from, [x, y]);
      if (studio.ratio) area = { ...area, height: area.width / studio.ratio, y: y < from[1] ? from[1] - area.width / studio.ratio : from[1] };
      if (area.width > 2 && area.height > 2) studio.crop = clampCrop(area);
      say(now, `${studio.crop!.width} × ${studio.crop!.height}`);
    }, (_, keep) => !keep && (studio.crop = start));
  }

  // Typing -----------------------------------------------------------------------------------------------

  const typed = $derived(studio.typing ? ((studio.items.find((item) => item.id === studio.typing) as Text | Bubble | undefined) ?? null) : null);
  function type(id: string) {
    studio.choose([id], true);
    studio.typing = id;
  }
  function write(text: string) {
    const id = studio.typing!;
    studio.edit([id], (item) => fitted({ ...item, text } as Item), false);
  }
  function stopTyping() {
    const { typing } = studio;
    if (!typing) return;
    const item = studio.items.find((one) => one.id === typing) as Text | undefined;
    studio.typing = null;
    // Nothing was written, so there is nothing to keep.
    if (item?.kind === "text" && !item.text.trim()) studio.change({ ...studio.sheet!, items: studio.items.filter((one) => one.id !== typing) }, false);
    studio.settle();
    if (studio.tool === "text" || studio.tool === "bubble") studio.use("select");
    if (item?.text.trim()) studio.choose([typing], true);
  }

  // The rest ---------------------------------------------------------------------------------------------

  function hover(event: PointerEvent) {
    pointer = pointAt(event);
    if (trail.length && studio.tool === "polygon") ahead = event.shiftKey ? geometry.straight(trail.at(-1)!, pointer) : pointer;
    if (acting) return;
    hovered = studio.tool === "select" ? (geometry.itemAt(studio.items, pointer, near, free)?.id ?? null) : null;
    if (studio.tool === "picker") picking = compositor.colourAt(...pointer);
  }
  function onkeydown(event: KeyboardEvent) {
    if (event.code === "Space" && !(event.target as Element).closest?.("input, textarea, button")) {
      space = true;
      event.preventDefault();
    }
    if (event.key === "Enter" && trail.length > 2) closePolygon();
    if (event.key === "Escape" && trail.length) {
      trail = [];
      ahead = null;
      event.stopImmediatePropagation();
    }
  }
  function onmenu(event: MouseEvent) {
    const point = pointAt(event);
    if (studio.tool === "polygon" && trail.length) {
      event.preventDefault();
      return closePolygon();
    }
    const under = geometry.itemAt(studio.items, point, near, free);
    if (under && !studio.chosen.has(under.id)) studio.choose([under.id]);
    if (!under && !studio.area) studio.choose([]);
    openContextMenu(event, menuItems);
  }
  function ondblclick(event: MouseEvent) {
    if (studio.tool === "polygon") return closePolygon();
    if (studio.tool !== "select") return;
    const item = geometry.itemAt(studio.items, pointAt(event), near, free);
    if (item?.kind === "text" || item?.kind === "bubble") type(item.id);
    // Into a group.
    else if (item?.group) studio.choose([item.id], true);
  }

  const cursor = $derived.by(() => {
    if (panning) return "grabbing";
    if (space) return "grab";
    const { tool } = studio;
    if (tool === "select") return hovered ? "move" : "default";
    if (tool === "area" || tool === "lasso") return pointer && inArea(pointer) ? "move" : "crosshair";
    if (tool === "text") return "text";
    if (tool === "eraser") return "none";
    return "crosshair";
  });
  const outline = $derived.by(() => {
    if (!hovered || acting || studio.chosen.has(hovered)) return null;
    const item = studio.items.find((one) => one.id === hovered);
    return item ? geometry.cornersOf(item).map(at) : null;
  });
  const path = (points: Point[]) => points.map((point) => at(point).map((value) => Math.round(value * 10) / 10).join(",")).join(" ");
  const turnAt = $derived.by((): { knob: Point; foot: Point } | null => {
    if (!box || ends || locked || studio.typing || studio.crop || only?.kind === "magnifier" || only?.kind === "spotlight") return null;
    const up = box.y * scale + studio.view.y < 40 && !box.turn ? 1 : -1;
    const foot: Point = [box.x + box.width / 2, up < 0 ? box.y : box.y + box.height];
    const far = 24 / scale;
    return { foot: at(geometry.turned(foot, geometry.middle(box), box.turn)), knob: at(geometry.turned([foot[0], foot[1] + up * far], geometry.middle(box), box.turn)) };
  });

  function grow(node: HTMLTextAreaElement) {
    node.focus();
    node.setSelectionRange(node.value.length, node.value.length);
  }
  const words = $derived.by(() => {
    if (!typed) return null;
    const isText = typed.kind === "text";
    const [across, down] = isText ? [0, 0] : paddingOf(typed);
    const made = layoutOf(typed, isText && (typed as Text).loose ? null : typed.width - across * 2);
    const height = Math.max(made.block.height, typed.letters * typed.lineHeight);
    const width = isText && (typed as Text).loose ? Math.max(made.block.width, typed.letters * 0.6) + typed.letters * 0.6 : typed.width - across * 2;
    const x = isText && (typed as Text).loose && typed.align !== "start" ? typed.x + (typed.width - width) * (typed.align === "end" ? 1 : 0.5) : typed.x + across;
    return { width, height, x, y: isText ? typed.y : typed.y + down + (typed.height - down * 2 - height) / 2, font: fontOf(contentOf(typed), typed.letters), spin: geometry.middle(typed) };
  });
</script>

<svelte:window {onkeydown} onkeyup={(event) => event.code === "Space" && (space = false)} onblur={() => (space = false)} />

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="room"
  dir="ltr"
  role="application"
  aria-label={t("image.stage")}
  data-tour="stage"
  tabindex="-1"
  bind:this={room}
  style:cursor
  {onwheel}
  onpointerdown={press}
  onpointermove={hover}
  onpointerleave={() => ((pointer = null), (hovered = null), (picking = null))}
  oncontextmenu={onmenu}
  {ondblclick}
>
  <canvas bind:this={paper}></canvas>
  <svg class="over" width="100%" height="100%" aria-hidden="true">
    {#if outline}<polygon class="hint" points={outline.map((point) => point.join(",")).join(" ")} />{/if}
    {#if marquee}
      {const [x, y] = $derived(at([marquee.x, marquee.y]))}
      <rect class="marquee" {x} {y} width={marquee.width * scale} height={marquee.height * scale} />
    {/if}
    {#each lines.x as x (x)}<line class="guide" x1={at([x, 0])[0]} x2={at([x, 0])[0]} y1="0" y2="100%" />{/each}
    {#each lines.y as y (y)}<line class="guide" y1={at([0, y])[1]} y2={at([0, y])[1]} x1="0" x2="100%" />{/each}
    {#if studio.area}<polygon class="ants under" points={path(studio.area)} /><polygon class="ants" points={path(studio.area)} />{/if}
    {#if trail.length}
      <polyline class="trail" points={path([...trail, ...(ahead ? [ahead] : [])])} />
      {#if studio.tool === "polygon"}{#each trail as point, index (index)}<circle class={["knob", { first: index === 0 && trail.length > 2 }]} cx={at(point)[0]} cy={at(point)[1]} r={index === 0 && trail.length > 2 ? 6 : 4} />{/each}{/if}
    {/if}

    {#if studio.crop}
      {const [x, y] = $derived(at([studio.crop.x, studio.crop.y]))}
      {const [w, h] = $derived([studio.crop.width * scale, studio.crop.height * scale])}
      <path class="shade" fill-rule="evenodd" d="M-9999-9999H99999V99999H-9999ZM{x} {y}H{x + w}V{y + h}H{x}Z" />
      <rect class="cropped" {x} {y} width={w} height={h} />
      {#each [1, 2] as third (third)}
        <line class="third" x1={x + (w * third) / 3} x2={x + (w * third) / 3} y1={y} y2={y + h} />
        <line class="third" y1={y + (h * third) / 3} y2={y + (h * third) / 3} x1={x} x2={x + w} />
      {/each}
      {#each GRIPS as { grip, name } (name)}
        {const [gx, gy] = $derived([x + ((grip[0] + 1) / 2) * w, y + ((grip[1] + 1) / 2) * h])}
        <path class="corner" d={grip[0] && grip[1] ? `M${gx - grip[0] * 18} ${gy}H${gx}V${gy - grip[1] * 18}` : grip[0] ? `M${gx} ${gy - 11}V${gy + 11}` : `M${gx - 11} ${gy}H${gx + 11}`} />
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <rect class="hold" x={gx - (grip[0] ? 12 : Math.max(12, w / 2 - 24))} y={gy - (grip[1] ? 12 : Math.max(12, h / 2 - 24))} width={grip[0] ? 24 : Math.max(24, w - 48)} height={grip[1] ? 24 : Math.max(24, h - 48)} style:cursor={cursorOf(grip, 0)} onpointerdown={(event) => resizeCrop(event, grip)} />
      {/each}
    {:else if box && !typed}
      {#if studio.picked.length > 1}{#each studio.picked as item (item.id)}<polygon class="member" points={path(geometry.cornersOf(item))} />{/each}{/if}
      {#if !ends}<polygon class={["frame", { locked }]} points={path(geometry.cornersOf(box))} />{/if}
      {#if turnAt}
        <line class="stem" x1={turnAt.foot[0]} y1={turnAt.foot[1]} x2={turnAt.knob[0]} y2={turnAt.knob[1]} />
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <circle class="knob" cx={turnAt.knob[0]} cy={turnAt.knob[1]} r="5.5" style:cursor="grab" onpointerdown={turn} />
      {/if}
      {#each grips as { grip, name } (name)}
        {const [x, y] = $derived(at(geometry.turned([box.x + ((grip[0] + 1) / 2) * box.width, box.y + ((grip[1] + 1) / 2) * box.height], geometry.middle(box), box.turn)))}
        <rect class="grip" x={x - 4.5} y={y - 4.5} width="9" height="9" rx="2" transform="rotate({box.turn} {x} {y})" />
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <rect class="hold" x={x - 11} y={y - 11} width="22" height="22" style:cursor={cursorOf(grip, box.turn)} onpointerdown={(event) => resize(event, grip)} />
      {/each}
      {#if ends && !locked}
        {#if only?.kind === "line"}
          {const [mx, my] = $derived(at(geometry.bendOf(ends, only.bend).middle))}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <circle class="knob soft" cx={mx} cy={my} r="5" onpointerdown={bend} />
        {/if}
        {#each ends as end, index (index)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <circle class="knob" cx={at(end)[0]} cy={at(end)[1]} r="5.5" onpointerdown={(event) => pull(event, index)} />
        {/each}
      {/if}
      {#if aim}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <circle class="knob aim" cx={at(aim)[0]} cy={at(aim)[1]} r="7" onpointerdown={point} />
      {/if}
    {/if}
    {#if studio.tool === "eraser" && pointer && !space}
      <circle class="rubber" cx={at(pointer)[0]} cy={at(pointer)[1]} r={Math.max(2, (studio.options.eraser * studio.unit * scale) / 2)} />
      <circle class="rubber dark" cx={at(pointer)[0]} cy={at(pointer)[1]} r={Math.max(3, (studio.options.eraser * studio.unit * scale) / 2 + 1)} />
    {/if}
  </svg>

  {#if typed && words}
    <textarea
      {@attach grow}
      aria-label={t("editor.text")}
      placeholder={t("editor.typeHere")}
      spellcheck="false"
      value={typed.text}
      wrap={typed.kind === "text" && typed.loose ? "off" : "soft"}
      style:font={words.font}
      style:line-height={typed.lineHeight}
      style:letter-spacing="{typed.letterSpacing}em"
      style:color={typed.color}
      style:text-align={typed.align}
      style:-webkit-text-stroke={typed.outline ? `${typed.outline * typed.letters * 0.32}px ${typed.outlineColor}` : "0"}
      style:background={typed.boxColor ?? "transparent"}
      style:width="{words.width}px"
      style:height="{words.height}px"
      style:transform="translate({at([words.x, words.y])[0]}px, {at([words.x, words.y])[1]}px) scale({scale})"
      style:rotate="{typed.turn}deg"
      style:transform-origin="0 0"
      onpointerdown={(event) => event.stopPropagation()}
      oninput={(event) => write(event.currentTarget.value)}
      onblur={stopTyping}
      onkeydown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape" || (event.key === "Enter" && (event.ctrlKey || event.metaKey))) event.currentTarget.blur();
      }}
    ></textarea>
  {/if}
  {#if note}<output class="note num" style:transform="translate({note.x}px, {note.y}px)">{note.text}</output>{/if}
  {#if picking && pointer}
    <output class="picked num" style:transform="translate({at(pointer)[0] + 18}px, {at(pointer)[1] + 18}px)"><i style:background={picking}></i>{picking}</output>
  {/if}
</div>

<style>
  .room {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    outline: none;
    background: var(--stage);
    touch-action: none;
  }
  canvas,
  .over {
    position: absolute;
    inset: 0;
    display: block;
    width: 100%;
    height: 100%;
  }
  .over {
    pointer-events: none;
    --line-width: 1.5px;
  }
  .over > :global(*) {
    vector-effect: non-scaling-stroke;
  }
  .frame,
  .hint,
  .member {
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.5;
  }
  .hint,
  .member {
    stroke-width: 1;
    opacity: 0.75;
  }
  .frame.locked {
    stroke-dasharray: 5 4;
  }
  .marquee {
    fill: color-mix(in srgb, var(--accent) 14%, transparent);
    stroke: var(--accent);
  }
  .guide {
    stroke: #ff3d8b;
    stroke-width: 1;
  }
  .grip,
  .knob {
    fill: #fff;
    stroke: var(--accent);
    stroke-width: 1.5;
    filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.45));
  }
  .knob,
  .hold {
    pointer-events: auto;
  }
  .knob {
    cursor: move;
  }
  .soft {
    fill: var(--accent);
    stroke: #fff;
  }
  .aim {
    fill: color-mix(in srgb, var(--accent) 55%, transparent);
    stroke: #fff;
    stroke-width: 2;
  }
  .first {
    fill: var(--accent);
  }
  .stem {
    stroke: var(--accent);
    stroke-width: 1.5;
  }
  .hold {
    fill: transparent;
  }
  .ants {
    fill: none;
    stroke: #fff;
    stroke-width: 1.25;
    stroke-dasharray: 5 5;
    animation: march 0.7s linear infinite;
  }
  .ants.under {
    stroke: #000;
    stroke-dasharray: none;
    animation: none;
  }
  @keyframes march {
    to {
      stroke-dashoffset: -10;
    }
  }
  .trail {
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.5;
  }
  .shade {
    fill: rgb(4 5 6 / 0.62);
  }
  .cropped {
    fill: none;
    stroke: rgb(255 255 255 / 0.85);
  }
  .third {
    stroke: rgb(255 255 255 / 0.28);
  }
  .corner {
    fill: none;
    stroke: #fff;
    stroke-width: 4;
  }
  .rubber {
    fill: rgb(255 255 255 / 0.18);
    stroke: #fff;
  }
  .rubber.dark {
    fill: none;
    stroke: rgb(0 0 0 / 0.7);
  }
  textarea {
    position: absolute;
    top: 0;
    left: 0;
    display: block;
    padding: 0;
    border: 0;
    outline: none;
    resize: none;
    overflow: hidden;
    white-space: pre-wrap;
    overflow-wrap: normal;
    paint-order: stroke fill;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }
  textarea[wrap="off"] {
    white-space: pre;
  }
  textarea::placeholder {
    color: inherit;
    opacity: 0.45;
    -webkit-text-stroke: 0;
  }
  .note,
  .picked {
    position: absolute;
    top: 0;
    left: 0;
    padding: 3px 8px;
    border-radius: var(--r1);
    background: rgb(10 11 12 / 0.84);
    color: #fff;
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
  }
  .picked {
    display: flex;
    align-items: center;
    gap: 7px;
    padding-inline-start: 5px;
  }
  .picked i {
    width: 18px;
    height: 18px;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.4);
  }
</style>
