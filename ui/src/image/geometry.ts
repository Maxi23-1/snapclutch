// Boxes, turning, lining up and hitting. Everything is in pixels of the picture.

import type { Base, Hole, Item, Line, Point, Polygon, Sheet, Stroke } from "./sheet";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export const clamp = (value: number, least: number, most: number) => Math.min(most, Math.max(least, value));
const RADIANS = Math.PI / 180;

export const right = (rect: Rect) => rect.x + rect.width;
export const bottom = (rect: Rect) => rect.y + rect.height;
export const middle = (rect: Rect): Point => [rect.x + rect.width / 2, rect.y + rect.height / 2];
export const between = (a: Point, b: Point): Rect => ({ x: Math.min(a[0], b[0]), y: Math.min(a[1], b[1]), width: Math.abs(a[0] - b[0]), height: Math.abs(a[1] - b[1]) });
export const grown = (rect: Rect, by: number): Rect => ({ x: rect.x - by, y: rect.y - by, width: rect.width + by * 2, height: rect.height + by * 2 });
export const touch = (a: Rect, b: Rect) => a.x < right(b) && b.x < right(a) && a.y < bottom(b) && b.y < bottom(a);

export function union(a: Rect | null, b: Rect | null): Rect | null {
  if (!a || !b) return a ?? b;
  const [x, y] = [Math.min(a.x, b.x), Math.min(a.y, b.y)];
  return { x, y, width: Math.max(right(a), right(b)) - x, height: Math.max(bottom(a), bottom(b)) - y };
}
export function common(a: Rect, b: Rect): Rect | null {
  const [x, y] = [Math.max(a.x, b.x), Math.max(a.y, b.y)];
  const [width, height] = [Math.min(right(a), right(b)) - x, Math.min(bottom(a), bottom(b)) - y];
  return width > 0 && height > 0 ? { x, y, width, height } : null;
}
/** To whole pixels, outwards. */
export function whole(rect: Rect): Rect {
  const [x, y] = [Math.floor(rect.x), Math.floor(rect.y)];
  return { x, y, width: Math.ceil(right(rect)) - x, height: Math.ceil(bottom(rect)) - y };
}

export function turned([x, y]: Point, [cx, cy]: Point, degrees: number): Point {
  if (!degrees) return [x, y];
  const [sin, cos] = [Math.sin(degrees * RADIANS), Math.cos(degrees * RADIANS)];
  return [cx + (x - cx) * cos - (y - cy) * sin, cy + (x - cx) * sin + (y - cy) * cos];
}

export function around(points: Point[]): Rect {
  const [xs, ys] = [points.map((point) => point[0]), points.map((point) => point[1])];
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
}

export function cornersOf(item: Rect & { turn: number }, by = 0): Point[] {
  const box = grown(item, by);
  const center = middle(item);
  return ([[box.x, box.y], [right(box), box.y], [right(box), bottom(box)], [box.x, bottom(box)]] as Point[]).map((point) => turned(point, center, item.turn));
}
/** The upright box around a turned one. */
export const boxOf = (item: Rect & { turn: number }, by = 0): Rect => (item.turn ? around(cornersOf(item, by)) : by ? grown(item, by) : { x: item.x, y: item.y, width: item.width, height: item.height });

/** From the picture into the item: not turned, not mirrored, from the corner of its box. */
export function toLocal(item: Base, point: Point): Point {
  const [x, y] = turned(point, middle(item), -item.turn);
  const [across, down] = [x - item.x, y - item.y];
  return [item.flipX ? item.width - across : across, item.flipY ? item.height - down : down];
}
export function fromLocal(item: Base, [x, y]: Point): Point {
  const point: Point = [item.x + (item.flipX ? item.width - x : x), item.y + (item.flipY ? item.height - y : y)];
  return turned(point, middle(item), item.turn);
}

/** How much larger an item is than it was drawn. Something without any width stays as it is. */
export const scaleOf = (item: Rect & { natural: Point }): Point => [item.natural[0] ? item.width / item.natural[0] : 1, item.natural[1] ? item.height / item.natural[1] : 1];

/** The corners of a line or polygon, in pixels of the picture. */
export function pointsOf(item: Line | Polygon): Point[] {
  const [sx, sy] = scaleOf(item);
  const points: Point[] = [];
  for (let at = 0; at < item.points.length; at += 2) points.push(fromLocal(item, [item.points[at] * sx, item.points[at + 1] * sy]));
  return points;
}
/** What an item needs so that its corners are there. It is not turned any more, because the corners are. */
export function through<T extends Line | Polygon>(points: Point[]): Pick<T, "x" | "y" | "width" | "height" | "natural" | "turn" | "flipX" | "flipY" | "points"> {
  const box = around(points);
  return { ...box, natural: [box.width, box.height], turn: 0, flipX: false, flipY: false, points: points.flatMap(([x, y]) => [x - box.x, y - box.y]) as T["points"] };
}

/** The point that a bent line goes through in its middle, and the one that pulls it there. */
export function bendOf([a, b]: Point[], bend: number): { middle: Point; pull: Point } {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const center: Point = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const at = (by: number): Point => [center[0] - dy * by, center[1] + dx * by];
  return { middle: at(bend), pull: at(bend * 2) };
}
/** The bend that brings the middle of a line to a point. */
export function bendTo([a, b]: Point[], [x, y]: Point): number {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const length = dx * dx + dy * dy;
  if (!length) return 0;
  const bend = ((x - (a[0] + b[0]) / 2) * -dy + (y - (a[1] + b[1]) / 2) * dx) / length;
  return Math.abs(bend) < 0.025 ? 0 : clamp(bend, -2, 2);
}

/** To the next eighth of a turn. */
export function straight(from: Point, to: Point): Point {
  const length = Math.hypot(to[0] - from[0], to[1] - from[1]);
  const angle = Math.round(Math.atan2(to[1] - from[1], to[0] - from[0]) / (Math.PI / 4)) * (Math.PI / 4);
  return [from[0] + Math.cos(angle) * length, from[1] + Math.sin(angle) * length];
}

// Lining up --------------------------------------------------------------------------------------------

export interface Guides {
  x: number[];
  y: number[];
}
export const NO_GUIDES: Guides = { x: [], y: [] };

/** Edges and middles that others line up with. */
export function targets(sheet: Sheet, without: ReadonlySet<string>): Guides {
  const guides: Guides = { x: [0, sheet.width / 2, sheet.width], y: [0, sheet.height / 2, sheet.height] };
  for (const item of sheet.items) {
    if (item.hidden || without.has(item.id)) continue;
    const box = boxOf(item);
    guides.x.push(box.x, box.x + box.width / 2, right(box));
    guides.y.push(box.y, box.y + box.height / 2, bottom(box));
  }
  return guides;
}

function nearest(places: number[], lines: number[], near: number): { by: number; line: number } | null {
  let best: { by: number; line: number } | null = null;
  for (const line of lines) for (const place of places) if (Math.abs(line - place) <= Math.abs(best?.by ?? near)) best = { by: line - place, line };
  return best;
}

/** How far a box has to go to line up, and with what. */
export function snapBox(box: Rect, guides: Guides, near: number): { x: number; y: number; lines: Guides } {
  const across = nearest([box.x, box.x + box.width / 2, right(box)], guides.x, near);
  const down = nearest([box.y, box.y + box.height / 2, bottom(box)], guides.y, near);
  return { x: across?.by ?? 0, y: down?.by ?? 0, lines: { x: across ? [across.line] : [], y: down ? [down.line] : [] } };
}
export function snapPoint([x, y]: Point, guides: Guides, near: number): { point: Point; lines: Guides } {
  const [across, down] = [nearest([x], guides.x, near), nearest([y], guides.y, near)];
  return { point: [across?.line ?? x, down?.line ?? y], lines: { x: across ? [across.line] : [], y: down ? [down.line] : [] } };
}

// Sizes ------------------------------------------------------------------------------------------------

/** Which side or corner is held: -1, 0 or 1 across and down. */
export type Grip = [-1 | 0 | 1, -1 | 0 | 1];

/**
 * The box after its grip was moved to a point. The opposite side stays where it is on the picture, also when the
 * box is turned. Pulling through to the other side mirrors it.
 */
export function resized(box: Rect & { turn: number }, [gx, gy]: Grip, to: Point, options: { keep?: boolean; center?: boolean; least?: number } = {}): Rect & { mirrorX: boolean; mirrorY: boolean } {
  const center = middle(box);
  const local = turned(to, center, -box.turn);
  const least = options.least ?? 1;
  const from = (side: -1 | 0 | 1, start: number, length: number, at: number): [number, number] => {
    if (!side) return [start, start + length];
    const held = side < 0 ? start : start + length;
    const other = options.center ? start + length - (at - held) - (side < 0 ? 0 : length) : side < 0 ? start + length : start;
    return [other, at];
  };
  let [ax, bx] = from(gx, box.x, box.width, local[0]);
  let [ay, by] = from(gy, box.y, box.height, local[1]);
  // Without a held side there is no direction, so it cannot be mirrored there.
  const mirrorX = gx !== 0 && Math.sign(bx - ax || gx) !== gx;
  const mirrorY = gy !== 0 && Math.sign(by - ay || gy) !== gy;
  let [width, height] = [Math.max(least, Math.abs(bx - ax)), Math.max(least, Math.abs(by - ay))];
  if (options.keep && box.width && box.height) {
    const by = gx && gy ? Math.max(width / box.width, height / box.height) : gx ? width / box.width : height / box.height;
    [width, height] = [box.width * by, box.height * by];
  }
  // The side that stays, in the space of the old box.
  const place = (side: number, other: number, length: number, start: number, before: number, mirrored: boolean) =>
    options.center || !side ? start + before / 2 - length / 2 : side * (mirrored ? -1 : 1) > 0 ? other : other - length;
  const x = place(gx, ax, width, box.x, box.width, mirrorX);
  const y = place(gy, ay, height, box.y, box.height, mirrorY);
  // The middle moved in the turned space, so it has to be turned back.
  const [cx, cy] = turned([x + width / 2, y + height / 2], center, box.turn);
  return { x: cx - width / 2, y: cy - height / 2, width, height, mirrorX, mirrorY };
}

/** Carries an item along when the box around it and others changes. */
export function carried<T extends Item>(item: T, from: Rect, to: Rect): T {
  const [sx, sy] = [from.width ? to.width / from.width : 1, from.height ? to.height / from.height : 1];
  // A turned item cannot be stretched along the picture, so it grows evenly.
  const quarter = Math.abs(item.turn % 180) === 90;
  const even = Math.sqrt(sx * sy);
  const [wide, high] = item.turn % 90 ? [even, even] : quarter ? [sy, sx] : [sx, sy];
  const [cx, cy] = middle(item);
  const [width, height] = [item.width * wide, item.height * high];
  return { ...item, ...sized(item, even), x: to.x + (cx - from.x) * sx - width / 2, y: to.y + (cy - from.y) * sy - height / 2, width, height };
}
/** Lines and letters that grow with an item. */
export function sized(item: Item, by: number): Partial<Item> {
  const change: Record<string, unknown> = {};
  if ("size" in item) change.size = Math.max(0.5, item.size * by);
  if ("corners" in item) change.corners = item.corners * by;
  if ("letters" in item) change.letters = item.letters * by;
  if (item.kind === "magnifier") change.from = [item.from[0] * by, item.from[1] * by];
  if (item.shadow) change.shadow = { ...item.shadow, blur: item.shadow.blur * by, distance: item.shadow.distance * by };
  return change as Partial<Item>;
}

// Hitting ----------------------------------------------------------------------------------------------

export function isInside(points: Point[], [x, y]: Point): boolean {
  let inside = false;
  for (let at = 0, last = points.length - 1; at < points.length; last = at++) {
    const [[ax, ay], [bx, by]] = [points[at], points[last]];
    if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
  }
  return inside;
}
export function farFrom([x, y]: Point, [ax, ay]: Point, [bx, by]: Point): number {
  const [dx, dy] = [bx - ax, by - ay];
  const length = dx * dx + dy * dy;
  const at = length ? clamp(((x - ax) * dx + (y - ay) * dy) / length, 0, 1) : 0;
  return Math.hypot(x - ax - dx * at, y - ay - dy * at);
}
export function farFromPath(point: Point, points: Point[], closed = false): number {
  if (points.length === 1) return Math.hypot(point[0] - points[0][0], point[1] - points[0][1]);
  let best = Infinity;
  for (let at = 1; at < points.length; at++) best = Math.min(best, farFrom(point, points[at - 1], points[at]));
  return closed ? Math.min(best, farFrom(point, points.at(-1)!, points[0])) : best;
}
export function curve([a, b]: Point[], bend: number, count = 24): Point[] {
  if (!bend) return [a, b];
  const { pull } = bendOf([a, b], bend);
  return Array.from({ length: count + 1 }, (_, at) => {
    const t = at / count;
    return [0, 1].map((side) => (1 - t) ** 2 * a[side] + 2 * t * (1 - t) * pull[side] + t * t * b[side]) as Point;
  });
}

function strokeHit(item: Stroke, point: Point, near: number): boolean {
  const [x, y] = toLocal(item, point);
  const [sx, sy] = scaleOf(item);
  const { points } = item;
  let last: Point = [points[0] * sx, points[1] * sy];
  const reach = item.size / 2 + near;
  if (points.length === 3) return Math.hypot(x - last[0], y - last[1]) <= reach;
  for (let at = 3; at < points.length; at += 3) {
    const next: Point = [points[at] * sx, points[at + 1] * sy];
    if (farFrom([x, y], last, next) <= reach) return true;
    last = next;
  }
  return false;
}

/** `exact` looks at what is drawn. Otherwise the inside of an empty frame counts too. */
export function hits(item: Item, point: Point, near: number, exact = true): boolean {
  if (item.kind === "stroke") return strokeHit(item, point, near);
  if (item.kind === "line") return farFromPath(point, curve(pointsOf(item), item.bend)) <= item.size * (item.look === "block" ? 1.5 : 0.8) + near;
  if (item.kind === "polygon") {
    const points = pointsOf(item);
    return ((item.fill !== null || !exact) && isInside(points, point)) || farFromPath(point, points, true) <= item.size / 2 + near;
  }
  const local = toLocal(item, point);
  const inBox = (by: number) => local[0] >= -by && local[1] >= -by && local[0] <= item.width + by && local[1] <= item.height + by;
  if (item.kind === "bubble") return inBox(near) || farFromPath(local, [[item.width / 2, item.height / 2], [item.tail[0] * item.width, item.tail[1] * item.height]]) <= near + item.width * 0.05;
  const reach = near + (item.kind === "shape" && item.stroke ? item.size / 2 : 0);
  if (!inBox(reach)) return false;
  const [rx, ry] = [item.width / 2, item.height / 2];
  const isRound = item.kind === "magnifier" || (item.kind === "shape" && item.form === "ellipse") || ((item.kind === "hide" || item.kind === "spotlight") && item.form === "ellipse") || (item.kind === "step" && item.look !== "square");
  const away = Math.hypot((local[0] - rx) / (rx + reach || 1), (local[1] - ry) / (ry + reach || 1));
  if (isRound && away > 1) return false;
  if (!exact || (item.kind === "shape" && item.fill !== null)) return true;
  if (item.kind !== "shape" && item.kind !== "spotlight") return true;
  // Only its edge can be seen.
  if (isRound) return away >= 1 - (reach * 2 + near) / Math.max(1, Math.min(rx, ry));
  const line = near + reach;
  if (item.kind === "shape" && item.form !== "rect") return true;
  return local[0] < line || local[1] < line || local[0] > item.width - line || local[1] > item.height - line;
}

/** What is under a point, the highest first in line. Empty frames are taken only if there is nothing else. */
export function itemAt(items: Item[], point: Point, near: number, usable: (item: Item) => boolean): Item | null {
  for (const exact of [true, false]) {
    for (let at = items.length - 1; at >= 0; at--) {
      const item = items[at];
      if (!item.hidden && usable(item) && hits(item, point, near, exact)) return item;
    }
  }
  return null;
}

/** A stroke or an area on the picture, as a hole in an item. */
export function holeIn(item: Item, points: Point[], size: number): Hole {
  return { natural: [item.width, item.height], points: points.flatMap((point) => toLocal(item, point)), size };
}

// Order ------------------------------------------------------------------------------------------------

/** Moves the chosen ones up or down past the next one that is not chosen, or all the way. */
export function reordered(items: Item[], chosen: ReadonlySet<string>, to: "front" | "back" | "up" | "down"): Item[] {
  const [mine, others] = [items.filter((item) => chosen.has(item.id)), items.filter((item) => !chosen.has(item.id))];
  if (!mine.length || !others.length) return items;
  if (to === "front") return [...others, ...mine];
  if (to === "back") {
    // What the picture lies on stays where it is.
    const ground = others[0].kind === "picture" && others[0].locked && items[0] === others[0] ? 1 : 0;
    return [...others.slice(0, ground), ...mine, ...others.slice(ground)];
  }
  const next = [...items];
  const step = to === "up" ? -1 : 1;
  for (let at = to === "up" ? next.length - 2 : 1; at >= 0 && at < next.length; at += step) {
    const other = at - step;
    if (chosen.has(next[at].id) && !chosen.has(next[other].id)) [next[at], next[other]] = [next[other], next[at]];
  }
  return next;
}

export type Side = "left" | "center" | "right" | "top" | "middle" | "bottom";

/** Lines up the boxes with each other, or a single one with the picture. */
export function aligned(boxes: Map<string, Rect>, side: Side, canvas: Rect): Map<string, Point> {
  const all = [...boxes.values()].reduce<Rect | null>(union, null);
  const to = boxes.size > 1 && all ? all : canvas;
  return new Map([...boxes].map(([id, box]) => [id, [
    side === "left" ? to.x - box.x : side === "right" ? right(to) - right(box) : side === "center" ? middle(to)[0] - middle(box)[0] : 0,
    side === "top" ? to.y - box.y : side === "bottom" ? bottom(to) - bottom(box) : side === "middle" ? middle(to)[1] - middle(box)[1] : 0,
  ]]));
}
/** The same distance between all of them. */
export function spread(boxes: Map<string, Rect>, way: "x" | "y"): Map<string, Point> {
  const length = way === "x" ? "width" : "height";
  const sorted = [...boxes].sort((a, b) => a[1][way] - b[1][way]);
  if (sorted.length < 3) return new Map();
  const [first, last] = [sorted[0][1], sorted.at(-1)![1]];
  const room = last[way] + last[length] - first[way] - sorted.reduce((sum, [, box]) => sum + box[length], 0);
  const gap = room / (sorted.length - 1);
  let at = first[way];
  return new Map(sorted.map(([id, box]) => {
    const by = at - box[way];
    at += box[length] + gap;
    return [id, way === "x" ? [by, 0] : [0, by]] as [string, Point];
  }));
}

// The whole sheet --------------------------------------------------------------------------------------

const moved = <T extends Item>(item: T, x: number, y: number): T => ({ ...item, x: item.x + x, y: item.y + y });

/** Cuts the canvas. What lies outside is only out of sight, so that a later change can bring it back. */
export const cropped = (sheet: Sheet, to: Rect): Sheet => {
  const box = whole({ ...to, x: Math.round(to.x), y: Math.round(to.y), width: Math.round(to.width), height: Math.round(to.height) });
  return { ...sheet, width: Math.max(1, box.width), height: Math.max(1, box.height), items: sheet.items.map((item) => moved(item, -box.x, -box.y)) };
};
/** Makes everything larger or smaller. */
export const enlarged = (sheet: Sheet, width: number, height: number): Sheet => ({
  ...sheet, width, height, items: sheet.items.map((item) => carried(item, { x: 0, y: 0, width: sheet.width, height: sheet.height }, { x: 0, y: 0, width, height })),
});
/** By a quarter, to the right or to the left. */
export function quarter(sheet: Sheet, way: 1 | -1): Sheet {
  const from: Point = [sheet.width / 2, sheet.height / 2];
  const by: Point = [(sheet.height - sheet.width) / 2, (sheet.width - sheet.height) / 2];
  return {
    ...sheet, width: sheet.height, height: sheet.width,
    items: sheet.items.map((item) => {
      const [x, y] = turned(middle(item), from, 90 * way);
      const next = { ...item, x: x + by[0] - item.width / 2, y: y + by[1] - item.height / 2 };
      if (item.kind === "magnifier") return { ...next, from: turned(item.from, [0, 0], 90 * way) } as Item;
      // Letters and numbers would lie on their side, but that is what turning a picture means.
      return { ...next, turn: upright(item.turn + 90 * way) };
    }),
  };
}
export const upright = (degrees: number) => ((((degrees + 180) % 360) + 360) % 360) - 180;

/** Mirrors the whole picture. Texts stay readable. */
export function mirrored(sheet: Sheet, way: "x" | "y"): Sheet {
  return {
    ...sheet,
    items: sheet.items.map((item) => {
      const [cx, cy] = middle(item);
      const place = way === "x" ? { x: sheet.width - cx - item.width / 2 } : { y: sheet.height - cy - item.height / 2 };
      if (item.kind === "magnifier") return { ...item, ...place, from: (way === "x" ? [-item.from[0], item.from[1]] : [item.from[0], -item.from[1]]) as Point };
      const keeps = item.kind === "text" || item.kind === "step" || item.kind === "bubble";
      const flip = keeps ? {} : way === "x" ? { flipX: !item.flipX } : { flipY: !item.flipY };
      return { ...item, ...place, ...flip, turn: upright(-item.turn), ...(item.kind === "bubble" ? { tail: (way === "x" ? [1 - item.tail[0], item.tail[1]] : [item.tail[0], 1 - item.tail[1]]) as Point } : {}) };
    }),
  };
}
