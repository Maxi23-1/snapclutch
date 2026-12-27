// The outlines of everything that is not drawn by hand. All of them start at the corner of their own box.

import { curve, farFromPath } from "./geometry";
import type { Bubble, Dash, Form, Line, Point } from "./sheet";

type Pen = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;

export function dashes(pen: Pen, dash: Dash, size: number) {
  pen.lineCap = dash === "dotted" ? "round" : "butt";
  pen.setLineDash(dash === "dashed" ? [size * 2.6, size * 1.7] : dash === "dotted" ? [0.01, size * 2] : []);
}

const polygon = (points: Point[]): Path2D => {
  const path = new Path2D();
  points.forEach((point, at) => (at ? path.lineTo(...point) : path.moveTo(...point)));
  path.closePath();
  return path;
};
/** Corners of a form with straight sides, as shares of its box. */
export const CORNERS: Partial<Record<Form, Point[]>> = {
  triangle: [[0.5, 0], [1, 1], [0, 1]],
  diamond: [[0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]],
  hexagon: [[0.25, 0], [0.75, 0], [1, 0.5], [0.75, 1], [0.25, 1], [0, 0.5]],
  star: Array.from({ length: 10 }, (_, at) => {
    const [angle, far] = [(at * Math.PI) / 5 - Math.PI / 2, at % 2 ? 0.2 : 0.525];
    return [0.5 + Math.cos(angle) * far, 0.5276 + Math.sin(angle) * far] as Point;
  }),
};

/** Straight lines with round corners. */
function rounded(points: Point[], radius: number): Path2D {
  if (!radius) return polygon(points);
  const path = new Path2D();
  const half = (a: Point, b: Point): Point => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  points.forEach((point, at) => {
    const next = points[(at + 1) % points.length];
    if (!at) path.moveTo(...half(points.at(-1)!, point));
    const [before] = [points.at(at - 1)!];
    const room = Math.min(Math.hypot(before[0] - point[0], before[1] - point[1]), Math.hypot(next[0] - point[0], next[1] - point[1])) / 2;
    path.arcTo(...point, ...half(point, next), Math.min(radius, room * 0.55));
    path.lineTo(...half(point, next));
  });
  path.closePath();
  return path;
}

export function formPath(form: Form, width: number, height: number, corners = 0): Path2D {
  const points = CORNERS[form];
  if (points) return rounded(points.map(([x, y]) => [x * width, y * height]), corners);
  const path = new Path2D();
  if (form === "ellipse") path.ellipse(width / 2, height / 2, width / 2, height / 2, 0, 0, Math.PI * 2);
  else if (form === "heart") {
    const at = (x: number, y: number): Point => [x * width, y * height];
    path.moveTo(...at(0.5, 1));
    path.bezierCurveTo(...at(0.12, 0.7), ...at(0, 0.5), ...at(0, 0.3));
    path.bezierCurveTo(...at(0, -0.05), ...at(0.4, -0.1), ...at(0.5, 0.2));
    path.bezierCurveTo(...at(0.6, -0.1), ...at(1, -0.05), ...at(1, 0.3));
    path.bezierCurveTo(...at(1, 0.5), ...at(0.88, 0.7), ...at(0.5, 1));
    path.closePath();
  } else path.roundRect(0, 0, width, height, Math.min(corners, width / 2, height / 2));
  return path;
}

export function pointsPath(points: number[], [sx, sy]: Point): Path2D {
  return polygon(Array.from({ length: points.length / 2 }, (_, at) => [points[at * 2] * sx, points[at * 2 + 1] * sy]));
}

// Speech bubbles ---------------------------------------------------------------------------------------

export function bubblePaths({ look, width, height, tail, size }: Pick<Bubble, "look" | "width" | "height" | "tail" | "size">): Path2D[] {
  const [tx, ty] = [tail[0] * width, tail[1] * height];
  const [cx, cy] = [width / 2, height / 2];
  const inside = tail[0] > 0.02 && tail[0] < 0.98 && tail[1] > 0.02 && tail[1] < 0.98;
  if (look === "thought") {
    const path = new Path2D();
    const count = Math.max(8, Math.min(22, Math.round((width + height) / Math.max(24, Math.min(width, height) * 0.42))));
    const at = (index: number): Point => {
      const angle = (index / count) * Math.PI * 2 - Math.PI / 2;
      return [cx + Math.cos(angle) * cx * 0.93, cy + Math.sin(angle) * cy * 0.9];
    };
    path.moveTo(...at(0));
    for (let index = 0; index < count; index++) {
      const [a, b] = [at(index), at(index + 1)];
      const [mx, my] = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
      const out = Math.hypot(b[0] - a[0], b[1] - a[1]) * 0.62;
      const far = Math.hypot(mx - cx, my - cy) || 1;
      path.quadraticCurveTo(mx + ((mx - cx) / far) * out, my + ((my - cy) / far) * out, ...b);
    }
    path.closePath();
    if (inside) return [path];
    const edge = Math.min(1, 1 / (Math.hypot((tx - cx) / cx, (ty - cy) / cy) || 1));
    const start: Point = [cx + (tx - cx) * edge * 1.02, cy + (ty - cy) * edge * 1.02];
    const large = Math.min(width, height) * 0.13;
    return [path, ...[0.28, 0.66, 1].map((share, index) => {
      const dot = new Path2D();
      dot.arc(start[0] + (tx - start[0]) * share, start[1] + (ty - start[1]) * share, Math.max(size, large * (1 - index * 0.3)), 0, 7);
      return dot;
    })];
  }
  if (look === "shout") {
    const count = 22;
    const angle = Math.atan2((ty - cy) / cy, (tx - cx) / cx);
    return [polygon(Array.from({ length: count * 2 }, (_, at) => {
      const turn = angle + (at / count) * Math.PI;
      if (!at && !inside) return [tx, ty];
      const far = at % 2 ? 0.8 : 1 + 0.12 * Math.sin(at * 2.7);
      return [cx + Math.cos(turn) * cx * far, cy + Math.sin(turn) * cy * far];
    }))];
  }
  const radius = Math.min(look === "round" ? Math.min(width, height) * 0.36 : Math.min(width, height) * 0.06, width / 2, height / 2);
  const path = new Path2D();
  if (inside) {
    path.roundRect(0, 0, width, height, radius);
    return [path];
  }
  // The tail grows out of the side that it points away from.
  const across = Math.abs(tx - cx) / width > Math.abs(ty - cy) / height;
  const side = across ? (tx > cx ? 1 : 3) : ty > cy ? 2 : 0;
  const length = across ? height : width;
  const broad = Math.min(Math.min(width, height) * 0.42, (length - radius * 2) * 0.9);
  const place = Math.max(radius + broad / 2, Math.min(length - radius - broad / 2, (across ? ty : tx) * 0.55 + (length / 2) * 0.45));
  const corners: Point[] = [[0, 0], [width, 0], [width, height], [0, height]];
  path.moveTo(radius, 0);
  corners.forEach((corner, at) => {
    const next = corners[(at + 1) % 4];
    const after = corners[(at + 2) % 4];
    if (at === side) {
      const along: Point = [Math.sign(next[0] - corner[0]), Math.sign(next[1] - corner[1])];
      const forth = at < 2 ? place : length - place;
      const base = (by: number): Point => [corner[0] + along[0] * (forth + by), corner[1] + along[1] * (forth + by)];
      path.lineTo(...base(-broad / 2));
      path.lineTo(tx, ty);
      path.lineTo(...base(broad / 2));
    }
    path.arcTo(...next, ...after, radius);
  });
  path.closePath();
  return [path];
}

// Arrows -----------------------------------------------------------------------------------------------

interface Track {
  points: Point[];
  /** Length up to each point. */
  far: number[];
  length: number;
}
function track(points: Point[]): Track {
  const far = [0];
  for (let at = 1; at < points.length; at++) far.push(far[at - 1] + Math.hypot(points[at][0] - points[at - 1][0], points[at][1] - points[at - 1][1]));
  return { points, far, length: far.at(-1)! };
}
/** The place at a length from the start, and the way it goes there. */
function along({ points, far, length }: Track, at: number): { point: Point; way: Point } {
  const wanted = Math.min(length, Math.max(0, at));
  let index = 1;
  while (index < points.length - 1 && far[index] < wanted) index++;
  const [a, b] = [points[index - 1], points[index]];
  const size = far[index] - far[index - 1] || 1;
  const share = (wanted - far[index - 1]) / size;
  return { point: [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share], way: [(b[0] - a[0]) / size, (b[1] - a[1]) / size] };
}
/** The part between two lengths, as far as it is drawn as a line. */
function part(way: Track, from: number, to: number): Point[] {
  const inner = way.points.filter((_, at) => way.far[at] > from && way.far[at] < to);
  return [along(way, from).point, ...inner, along(way, to).point];
}
const line = (points: Point[]): Path2D => {
  const path = new Path2D();
  points.forEach((point, at) => (at ? path.lineTo(...point) : path.moveTo(...point)));
  return path;
};
/** A band along the line whose width changes from start to end. */
function band(way: Track, from: number, to: number, start: number, end: number): Point[] {
  const count = Math.max(2, Math.min(40, Math.ceil(way.points.length)));
  const [left, back]: [Point[], Point[]] = [[], []];
  for (let at = 0; at <= count; at++) {
    const share = at / count;
    const { point, way: [dx, dy] } = along(way, from + (to - from) * share);
    const half = (start + (end - start) * share) / 2;
    left.push([point[0] - dy * half, point[1] + dx * half]);
    back.unshift([point[0] + dy * half, point[1] - dx * half]);
  }
  return [...left, ...back];
}
/** A head that ends at a length and looks along the line, or against it. */
function head(way: Track, at: number, long: number, broad: number, notch: number, against = false): Point[] {
  const tip = along(way, at).point;
  const foot = along(way, against ? at + long : at - long).point;
  const far = Math.hypot(tip[0] - foot[0], tip[1] - foot[1]) || 1;
  const [dx, dy] = [(tip[0] - foot[0]) / far, (tip[1] - foot[1]) / far];
  const [bx, by] = [tip[0] - dx * long, tip[1] - dy * long];
  return [tip, [bx - (dy * broad) / 2, by + (dx * broad) / 2], [bx + dx * long * notch, by + dy * long * notch], [bx + (dy * broad) / 2, by - (dx * broad) / 2]];
}

/** Draws a line or arrow with the colour that the pen has for both filling and lines. */
export function drawLine(pen: Pen, { look, bend, size, dash, points }: Pick<Line, "look" | "bend" | "size" | "dash" | "points">, [sx, sy]: Point) {
  const [a, b]: Point[] = [[points[0] * sx, points[1] * sy], [points[2] * sx, points[3] * sy]];
  const way = track(curve([a, b], bend, 40));
  const { length } = way;
  pen.lineJoin = "round";
  pen.lineWidth = size;
  if (length < 0.5) return;
  const body = (from: number, to: number) => {
    if (to <= from) return;
    dashes(pen, dash, size);
    if (dash === "solid") pen.lineCap = "round";
    pen.stroke(line(part(way, from, to)));
    pen.setLineDash([]);
  };
  /** Filled, with corners that are a little round. */
  const solid = (points: Point[], soft = size * 0.35) => {
    const path = polygon(points);
    pen.fill(path);
    pen.lineWidth = soft;
    pen.lineCap = "round";
    pen.stroke(path);
    pen.lineWidth = size;
  };
  if (look === "line") return body(0, length);
  const scale = Math.min(1, length / (size * 5));
  if (look === "sharp") {
    const [long, broad] = [size * 4.6 * scale, size * 4 * scale];
    solid(band(way, 0, length - long * 0.72, size * 0.25, size * 1.25), size * 0.25);
    return solid(head(way, length - size * 0.12, long, broad, 0.24), size * 0.25);
  }
  if (look === "block") {
    const [long, broad] = [size * 4 * scale, size * 5 * scale];
    const tip = head(way, length, long, broad, 0);
    const shaft = band(way, 0, length - long, size * 2.1, size * 2.1);
    const half = shaft.length / 2;
    const outline = polygon([...shaft.slice(0, half), tip[1], tip[0], tip[3], ...shaft.slice(half)]);
    // An edge around it, so that it is seen on anything.
    pen.save();
    pen.strokeStyle = "#ffffff";
    pen.lineWidth = size * 0.9;
    pen.stroke(outline);
    pen.restore();
    return pen.fill(outline);
  }
  if (look === "open" || look === "hand") {
    const [long, broad] = [size * 4.2 * scale, size * 4.4 * scale];
    const [tip, left, , other] = head(way, length, long, broad, 0);
    if (look === "open") {
      body(0, length);
      pen.lineCap = "round";
      return pen.stroke(line([left, tip, other]));
    }
    // As if drawn in one go: it trembles a little, always in the same way, and the head is not quite even.
    const shaky = part(way, 0, length).map((point, at, all): Point => {
      const near = Math.sin((at / (all.length - 1)) * Math.PI);
      return [point[0] + Math.sin(at * 1.9 + 1) * size * 0.16 * near, point[1] + Math.cos(at * 1.35) * size * 0.2 * near];
    });
    const strokes: [Point[], number][] = [[length > size * 8 && shaky.length < 4 ? wobble(shaky[0], shaky.at(-1)!, size) : shaky, 1], [swing(left, tip, size), 0.95], [swing(tip, [other[0] + (tip[0] - other[0]) * 0.1, other[1] + (tip[1] - other[1]) * 0.1], size), 0.85]];
    pen.lineCap = "round";
    for (const [points, thick] of strokes) {
      pen.lineWidth = size * thick;
      pen.stroke(line(points));
    }
    return;
  }
  const [long, broad] = [size * 3.6 * scale, size * 3.7 * scale];
  const start = look === "double" ? long * 0.8 : 0;
  body(start, length - long * 0.8);
  solid(head(way, length - size * 0.2, long, broad, 0));
  if (look === "double") solid(head(way, size * 0.2, long, broad, 0, true));
  if (look === "dot") {
    pen.beginPath();
    pen.arc(...a, size * 1.35, 0, 7);
    pen.fill();
  }
}
function wobble(a: Point, b: Point, size: number): Point[] {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const length = Math.hypot(dx, dy) || 1;
  return Array.from({ length: 25 }, (_, at) => {
    const share = at / 24;
    const by = Math.sin(share * Math.PI) * (Math.sin(share * 9) * 0.35 + 0.55) * Math.min(size * 1.4, length * 0.03);
    return [a[0] + dx * share - (dy / length) * by, a[1] + dy * share + (dx / length) * by];
  });
}
function swing(a: Point, b: Point, size: number): Point[] {
  const length = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  return curve([a, b], (size * 0.35) / length, 10);
}
/** How far a line reaches over its box. */
export const lineReach = (item: Pick<Line, "look" | "size" | "bend" | "points">, [sx, sy]: Point): number => {
  const [a, b]: Point[] = [[item.points[0] * sx, item.points[1] * sy], [item.points[2] * sx, item.points[3] * sy]];
  const heads = item.look === "line" ? 0.6 : item.look === "block" ? 3 : 2.5;
  return item.size * heads + (item.bend ? farFromPath(curve([a, b], item.bend, 2)[1], [a, b]) : 0) + 1;
};
