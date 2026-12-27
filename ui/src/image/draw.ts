// Draws one item. Everything that needs what lies under it is in `compositor.ts`.

import type { Blend, TextContent } from "../lib/api";
import { PLAIN } from "../editor/fonts";
import { drawText, layout, type Layout } from "../editor/text";
import { boxOf, grown, middle, scaleOf, union, whole, type Rect } from "./geometry";
import type { Pictures } from "./pictures";
import { bubblePaths, dashes, drawLine, formPath, lineReach, pointsPath } from "./shapes";
import type { Base, Bubble, Item, Kind, Words } from "./sheet";
import { drawingOf } from "./stickers";
import { drawHole, drawStroke } from "./strokes";

export type Pen = OffscreenCanvasRenderingContext2D;

export const MIXES: Record<Blend, GlobalCompositeOperation> = {
  normal: "source-over", add: "lighter", multiply: "multiply", screen: "screen", overlay: "overlay", softLight: "soft-light", lighten: "lighten", darken: "darken", difference: "difference",
};
/** These are made of what lies under them. */
const SEES = new Set<Kind>(["hide", "spotlight", "magnifier"]);
export const sees = (item: Item) => SEES.has(item.kind);
export const dependsOnGround = (item: Item) => sees(item) || item.blend !== "normal";

// Texts ------------------------------------------------------------------------------------------------

/** The titles of the video editor count in shares of a canvas. This one is as high as it is easy to count with. */
const CANVAS = 1000;
/** What that one keeps free at the edges. */
const WIDEST = 0.92;

export const contentOf = (words: Words): TextContent => ({
  type: "text", text: words.text, font: words.font, weight: words.weight, italic: words.italic, size: words.letters / CANVAS, color: words.color, align: words.align,
  outline: words.outline, outlineColor: words.outlineColor, shadow: 0, boxColor: words.boxColor, letterSpacing: words.letterSpacing, lineHeight: words.lineHeight, animation: null,
});
export const layoutOf = (words: Words, width: number | null): Layout => layout(contentOf(words), { width: (width ?? 1e6) / WIDEST, height: CANVAS }, 1);

/** Room between a bubble and its text. */
export const paddingOf = ({ look, letters }: Pick<Bubble, "look" | "letters">): [number, number] => {
  const wide = look === "round" || look === "box" ? 0.7 : 1.5;
  return [letters * wide, letters * (wide * 0.62)];
};

/** How large the box has to be for what it says. The width of a bubble is only made larger, never smaller. */
export function fitted<T extends Item>(item: T): T {
  if (item.kind === "text") {
    const { block } = layoutOf(item, item.loose ? null : item.width);
    return { ...item, width: item.loose ? Math.ceil(block.width) : item.width, height: Math.ceil(block.height) };
  }
  if (item.kind === "bubble") {
    const [across, down] = paddingOf(item);
    const { block } = layoutOf(item, Math.max(item.letters * 2, item.width - across * 2));
    return { ...item, height: Math.max(item.height, Math.ceil(block.height + down * 2)) };
  }
  return item;
}

function drawWords(pen: Pen, words: Words, x: number, y: number, width: number, height: number, wrap: number | null) {
  if (!words.text.trim()) return;
  const made = layoutOf(words, wrap);
  const free = width - made.block.width;
  const across = words.align === "start" ? 0 : words.align === "end" ? free : free / 2;
  pen.save();
  pen.translate(x + across - made.margin.x, y + (height - made.block.height) / 2 - made.margin.y);
  drawText(pen, made, 0);
  pen.restore();
}

// Everything else --------------------------------------------------------------------------------------

/** Puts the start of the pen into the corner of the box, turned and mirrored like the item. */
export function enter(pen: Pen, item: Base) {
  const [cx, cy] = middle(item);
  pen.translate(cx, cy);
  if (item.turn) pen.rotate((item.turn * Math.PI) / 180);
  if (item.flipX || item.flipY) pen.scale(item.flipX ? -1 : 1, item.flipY ? -1 : 1);
  pen.translate(-item.width / 2, -item.height / 2);
}

function drawFilled(pen: Pen, paths: Path2D[], item: { fill: string | null; stroke: string | null; size: number; dash: "solid" | "dashed" | "dotted" }) {
  if (item.fill) {
    pen.fillStyle = item.fill;
    paths.forEach((path) => pen.fill(path));
  }
  if (!item.stroke || !item.size) return;
  pen.strokeStyle = item.stroke;
  pen.lineWidth = item.size;
  pen.lineJoin = "miter";
  pen.miterLimit = 6;
  dashes(pen, item.dash, item.size);
  paths.forEach((path) => pen.stroke(path));
  pen.setLineDash([]);
}

/** Bold digits in white can be read on more colours than the strict numbers say. */
function inkFor(color: string) {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
  return r * 0.299 + g * 0.587 + b * 0.114 > 165 ? "#101113" : "#ffffff";
}

/** Draws it at its place, without its shadow, its holes and how it mixes. */
export function drawItem(pen: Pen, item: Item, pictures: Pictures) {
  const { width, height } = item;
  pen.save();
  enter(pen, item);
  switch (item.kind) {
    case "picture": {
      const source = pictures.develop(item);
      if (!source) break;
      const [left, top, right, bottom] = item.crop;
      const [w, h] = [source.width, source.height];
      const path = item.corners || item.stroke ? formPath("rect", width, height, item.corners) : null;
      if (path) {
        pen.save();
        pen.clip(path);
      }
      pen.imageSmoothingQuality = "high";
      pen.drawImage(source, left * w, top * h, Math.max(1, (1 - left - right) * w), Math.max(1, (1 - top - bottom) * h), 0, 0, width, height);
      if (path) pen.restore();
      if (path && item.stroke) drawFilled(pen, [path], { fill: null, stroke: item.stroke, size: item.size, dash: "solid" });
      break;
    }
    case "stroke":
      pen.strokeStyle = pen.fillStyle = item.color;
      drawStroke(pen, item.brush, item.points, item.size, scaleOf(item));
      break;
    case "shape":
      drawFilled(pen, [formPath(item.form, width, height, item.corners)], item);
      break;
    case "polygon":
      drawFilled(pen, [pointsPath(item.points, scaleOf(item))], item);
      break;
    case "line":
      pen.strokeStyle = pen.fillStyle = item.color;
      drawLine(pen, item, scaleOf(item));
      break;
    case "text":
      drawWords(pen, item, 0, 0, width, height, item.loose ? null : width);
      break;
    case "bubble": {
      // A line over the edge of a trail of dots looks better under the fill.
      drawFilled(pen, bubblePaths(item), item);
      const [across, down] = paddingOf(item);
      drawWords(pen, item, across, down, width - across * 2, height - down * 2, Math.max(item.letters * 2, width - across * 2));
      break;
    }
    case "step": {
      const text = String(item.number);
      const edge = Math.min(width, height);
      const ring = item.look === "ring";
      const line = edge * 0.075;
      const path = new Path2D();
      if (item.look === "square") path.roundRect(0, 0, width, height, edge * 0.24);
      else if (item.look === "pin") {
        // A drop whose tip is at the lower edge.
        const r = width * 0.42;
        path.arc(width / 2, r + line / 2, r, Math.PI * 0.86, Math.PI * 0.14);
        path.lineTo(width / 2, height);
        path.closePath();
      } else path.ellipse(width / 2, height / 2, width / 2 - line / 2, height / 2 - line / 2, 0, 0, 7);
      pen.fillStyle = ring ? "#ffffff" : item.color;
      pen.strokeStyle = ring ? item.color : "#ffffff";
      pen.lineWidth = ring ? line * 1.5 : line;
      pen.lineJoin = "round";
      pen.fill(path);
      if (item.look !== "square") pen.stroke(path);
      const letters = edge * (text.length > 2 ? 0.36 : text.length > 1 ? 0.46 : 0.56) * (item.look === "pin" ? 0.86 : 1);
      pen.font = `750 ${letters}px "${PLAIN}", sans-serif`;
      pen.textAlign = "center";
      pen.textBaseline = "alphabetic";
      pen.fillStyle = ring ? item.color : inkFor(item.color);
      pen.fillText(text, width / 2, (item.look === "pin" ? width * 0.42 + line / 2 : height / 2) + letters * 0.36);
      break;
    }
    case "sticker": {
      const drawing = drawingOf(item.sign);
      if (!drawing) {
        const size = Math.min(width, height);
        pen.font = `${size * 0.8}px "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif`;
        pen.textAlign = "center";
        pen.textBaseline = "alphabetic";
        pen.fillStyle = "#000000";
        const box = pen.measureText(item.sign);
        pen.fillText(item.sign, width / 2 + (box.actualBoundingBoxLeft - box.actualBoundingBoxRight) / 2, height / 2 + (box.actualBoundingBoxAscent - box.actualBoundingBoxDescent) / 2);
        break;
      }
      pen.scale(width / 100, height / 100);
      pen.lineCap = pen.lineJoin = "round";
      const path = new Path2D(drawing.path);
      // A white edge, like something that was cut out.
      pen.strokeStyle = "#ffffff";
      pen.lineWidth = (drawing.line ?? 0) + 10;
      pen.stroke(path);
      for (const { color, path, line } of [drawing, ...(drawing.over ? [drawing.over] : [])]) {
        pen.fillStyle = pen.strokeStyle = color;
        pen.lineWidth = line ?? 1;
        if (line) pen.stroke(new Path2D(path));
        else pen.fill(new Path2D(path));
      }
      break;
    }
  }
  pen.restore();
}

export function drawHoles(pen: Pen, item: Item) {
  if (!item.holes.length) return;
  pen.save();
  enter(pen, item);
  pen.globalCompositeOperation = "destination-out";
  for (const hole of item.holes) drawHole(pen, hole.points, hole.size, scaleOf({ ...item, natural: hole.natural }));
  pen.restore();
}

/** How far it reaches over its box. */
function reach(item: Item): number {
  switch (item.kind) {
    case "stroke": return item.size / 2 + 1;
    case "line": return lineReach(item, scaleOf(item));
    case "shape": return item.stroke ? item.size * (item.form === "star" || item.form === "triangle" ? 2 : 0.75) + 1 : 1;
    case "polygon": return item.stroke ? item.size * 3 + 1 : 1;
    case "picture": return item.stroke ? item.size / 2 + 1 : 0;
    case "text": return layoutOf(item, item.loose ? null : item.width).margin.x + 2;
    case "bubble": return item.size + Math.min(item.width, item.height) * (item.look === "shout" || item.look === "thought" ? 0.2 : 0) + 2;
    case "sticker": return Math.max(item.width, item.height) * 0.1;
    case "magnifier": return item.size + 2;
    case "step": return 1;
    case "hide": case "spotlight": return 1;
  }
}
const farOf = (item: Base) => (item.shadow ? item.shadow.blur + Math.abs(item.shadow.distance) : 0);

/** The part of the picture that the glass shows. */
export function seenBy(item: Extract<Item, { kind: "magnifier" }>): Rect {
  const [cx, cy] = middle(item);
  const [w, h] = [item.width / item.zoom, item.height / item.zoom];
  return { x: cx + item.from[0] - w / 2, y: cy + item.from[1] - h / 2, width: w, height: h };
}

/** Everything that it may have drawn on, in whole pixels. */
export function boundsOf(item: Item): Rect {
  let box = boxOf(item, reach(item));
  if (item.kind === "bubble") {
    const tail = { x: item.x + item.tail[0] * item.width, y: item.y + item.tail[1] * item.height, width: 0, height: 0 };
    const far = Math.min(item.width, item.height) * 0.15 + item.size * 2;
    // Turned around the same middle as the bubble itself.
    const all = union(item, grown(tail, far))!;
    const [cx, cy] = middle(item);
    const most = Math.max(...[[all.x, all.y], [all.x + all.width, all.y], [all.x, all.y + all.height], [all.x + all.width, all.y + all.height]].map(([x, y]) => Math.hypot(x - cx, y - cy)));
    box = union(box, item.turn ? { x: cx - most, y: cy - most, width: most * 2, height: most * 2 } : all)!;
  }
  if (item.kind === "magnifier") box = union(box, grown(seenBy(item), item.size + 2))!;
  return whole(item.shadow ? grown(box, farOf(item) * 1.2) : box);
}
