// Drawing by hand. A stroke is drawn piece by piece in the same way while it grows and when it is finished, so
// letting go never changes how it looks.

import type { Brush, Point } from "./sheet";

type Pen = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;

/** How thick a pen is at a pressure, as a share of its size. */
const thick = (pressure: number) => 0.28 + 0.72 * pressure;
/** Marks closer than this say nothing new. */
const CLOSEST = 0.6;

/** Takes the pointer's places and makes a calm line of them. */
export class Tracer {
  /** x, y, pressure */
  readonly points: number[] = [];
  #last: Point | null = null;
  #pressure = 0.8;
  #time = 0;
  readonly #calm: number;
  readonly #size: number;
  /** Thickness follows the pressure of a pen, or the speed of a mouse. */
  readonly #varies: boolean;

  constructor(size: number, calm: number, varies: boolean) {
    this.#size = size;
    this.#calm = calm;
    this.#varies = varies;
  }

  /** `time` in milliseconds. Mice tell where they are 60 or 1000 times a second, and both should look the same. */
  add([x, y]: Point, pressure: number | null, time: number) {
    const last = this.#last;
    const passed = Math.max(0.5, time - this.#time);
    if (!last) {
      if (pressure !== null) this.#pressure = pressure;
      this.#time = time;
      return this.#put([x, y]);
    }
    const pull = 1 - this.#calm * 0.86;
    const next: Point = [last[0] + (x - last[0]) * pull, last[1] + (y - last[1]) * pull];
    const far = Math.hypot(next[0] - last[0], next[1] - last[1]);
    if (far < CLOSEST) return;
    this.#time = time;
    if (pressure !== null) this.#pressure += (pressure - this.#pressure) * 0.45;
    else {
      // Fast is thin, slow is thick, and neither all of a sudden.
      const speed = Math.min(1, far / passed / this.#size);
      this.#pressure += (1 - speed * 0.7 - this.#pressure) * (1 - Math.exp(-passed / 70));
    }
    this.#put(next);
  }

  /** The calm line lags behind, and has to arrive in the end. */
  finish([x, y]: Point) {
    const last = this.#last;
    if (last && Math.hypot(x - last[0], y - last[1]) >= CLOSEST) this.#put([x, y]);
  }

  #put(point: Point) {
    this.#last = point;
    this.points.push(round(point[0]), round(point[1]), this.#varies ? round(this.#pressure) : 1);
  }
}
const round = (value: number) => Math.round(value * 100) / 100;

/** A straight stroke, for when Shift is held. */
export const ruled = (from: Point, to: Point): number[] => [from[0], from[1], 1, (from[0] + to[0]) / 2, (from[1] + to[1]) / 2, 1, to[0], to[1], 1];

/**
 * Draws from the piece `first` on. Piece `n` lies around point `n`, so the last one changes when another point
 * follows, but is only covered by it, never wrong.
 */
export function drawStroke(pen: Pen, brush: Brush, points: number[], size: number, [sx, sy]: Point, first = 0) {
  const count = points.length / 3;
  const at = (index: number): Point => [points[index * 3] * sx, points[index * 3 + 1] * sy];
  const width = (index: number) => (brush === "pen" ? size * thick(points[index * 3 + 2]) : size);
  const half = (a: Point, b: Point): Point => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  pen.lineJoin = "round";
  if (count === 1) {
    pen.beginPath();
    if (brush === "highlighter") pen.rect(at(0)[0] - size / 4, at(0)[1] - size / 2, size / 2, size);
    else pen.arc(...at(0), width(0) / 2, 0, 7);
    return pen.fill();
  }
  if (brush !== "pen") {
    // All in one, because flat ends would leave gaps between pieces.
    pen.lineCap = brush === "highlighter" ? "butt" : "round";
    pen.lineWidth = size;
    pen.beginPath();
    pen.moveTo(...at(0));
    for (let index = 1; index < count - 1; index++) pen.quadraticCurveTo(...at(index), ...half(at(index), at(index + 1)));
    pen.lineTo(...at(count - 1));
    return pen.stroke();
  }
  pen.lineCap = "round";
  const piece = (from: Point, over: Point, to: Point, start: number, end: number) => {
    const steps = Math.max(1, Math.min(12, Math.ceil(Math.max((Math.abs(end - start) / size) * 40, (Math.hypot(to[0] - from[0], to[1] - from[1]) / size) * 0.8))));
    if (steps === 1) {
      pen.lineWidth = (start + end) / 2;
      pen.beginPath();
      pen.moveTo(...from);
      pen.quadraticCurveTo(...over, ...to);
      return pen.stroke();
    }
    let last = from;
    for (let step = 1; step <= steps; step++) {
      const t = step / steps;
      const next: Point = [0, 1].map((side) => (1 - t) ** 2 * from[side] + 2 * t * (1 - t) * over[side] + t * t * to[side]) as Point;
      pen.lineWidth = start + (end - start) * (t - 0.5 / steps);
      pen.beginPath();
      pen.moveTo(...last);
      pen.lineTo(...next);
      pen.stroke();
      last = next;
    }
  };
  for (let index = Math.max(0, first); index < count; index++) {
    const [before, now, after] = [Math.max(0, index - 1), index, Math.min(count - 1, index + 1)];
    const from = index === 0 ? at(0) : half(at(before), at(now));
    const to = index === count - 1 ? at(now) : half(at(now), at(after));
    piece(from, at(now), to, index === 0 ? width(0) : (width(before) + width(now)) / 2, index === count - 1 ? width(now) : (width(now) + width(after)) / 2);
  }
}

/** What an eraser takes away. Drawn over what is there with `destination-out`. */
export function drawHole(pen: Pen, points: number[], size: number, [sx, sy]: Point, from = 0) {
  pen.beginPath();
  const start = Math.max(0, from);
  pen.moveTo(points[start * 2] * sx, points[start * 2 + 1] * sy);
  for (let at = start * 2 + 2; at < points.length; at += 2) pen.lineTo(points[at] * sx, points[at + 1] * sy);
  if (!size) return pen.fill();
  // A single place is a dot.
  if (points.length - start * 2 <= 2) pen.lineTo(points[start * 2] * sx + 0.01, points[start * 2 + 1] * sy);
  pen.lineWidth = size;
  pen.lineCap = pen.lineJoin = "round";
  pen.stroke();
}
