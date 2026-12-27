// The finished picture: everything on one canvas, with what is around it, and as a file.

import { boundsOf, drawHoles, drawItem, MIXES, sees } from "./draw";
import { drawFramed, outerOf } from "./frame";
import { around, common, whole, type Rect } from "./geometry";
import type { Compositor } from "./compositor";
import { dataOf, type Pictures } from "./pictures";
import type { Id, Point, Sheet } from "./sheet";

/** One picture without layers. What was covered in it is not in here any more. */
export function flatten(sheet: Sheet, compositor: Compositor): OffscreenCanvas {
  compositor.update(sheet);
  const outer = outerOf(sheet.frame, sheet.width, sheet.height);
  const canvas = new OffscreenCanvas(outer.width, outer.height);
  const pen = canvas.getContext("2d")!;
  pen.translate(outer.x, outer.y);
  drawFramed(pen, sheet.frame, sheet.width, sheet.height, 1, () => pen.drawImage(compositor.canvas, 0, 0));
  return canvas;
}

/** A part of the picture, either as it is seen or only of some items. */
export function partOf(sheet: Sheet, pictures: Pictures, flat: OffscreenCanvas, area: Point[] | null, only: ReadonlySet<Id> | null, room?: Rect): { canvas: OffscreenCanvas; x: number; y: number } | null {
  const mine = only && sheet.items.filter((item) => only.has(item.id) && !item.hidden);
  // Something that shows its ground cannot be taken without it.
  const seen = !mine || mine.some(sees);
  let box = area ? whole(around(area)) : mine && !seen ? mine.map(boundsOf).reduce((a, b) => whole({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.max(a.x + a.width, b.x + b.width) - Math.min(a.x, b.x), height: Math.max(a.y + a.height, b.y + b.height) - Math.min(a.y, b.y) })) : room ? whole(room) : null;
  if (box && seen) box = common(box, { x: 0, y: 0, width: sheet.width, height: sheet.height });
  if (!box || box.width < 1 || box.height < 1) return null;
  const canvas = new OffscreenCanvas(box.width, box.height);
  const pen = canvas.getContext("2d")!;
  pen.translate(-box.x, -box.y);
  if (area) {
    pen.beginPath();
    area.forEach(([x, y], at) => (at ? pen.lineTo(x, y) : pen.moveTo(x, y)));
    pen.clip();
  }
  if (seen) pen.drawImage(flat, 0, 0);
  else {
    for (const item of mine) {
      // On a sheet of its own, so that holes only go through the item itself.
      const layer = new OffscreenCanvas(box.width, box.height);
      const own = layer.getContext("2d")!;
      own.translate(-box.x, -box.y);
      drawItem(own, item, pictures);
      drawHoles(own, item);
      pen.save();
      pen.globalAlpha = item.opacity;
      pen.globalCompositeOperation = MIXES[item.blend];
      if (item.shadow) Object.assign(pen, { shadowColor: item.shadow.color + Math.round(item.shadow.opacity * 255).toString(16).padStart(2, "0"), shadowBlur: item.shadow.blur, shadowOffsetY: item.shadow.distance });
      pen.drawImage(layer, box.x, box.y);
      pen.restore();
    }
  }
  return { canvas, x: box.x, y: box.y };
}

/** PNG as base64, the way the Rust side takes it. */
export async function dataUrl(canvas: OffscreenCanvas): Promise<string> {
  const data = await dataOf(await canvas.convertToBlob({ type: "image/png" }));
  return data.slice(data.indexOf(",") + 1);
}

export type Format = "png" | "jpg" | "webp";
const TYPES: Record<Format, string> = { png: "image/png", jpg: "image/jpeg", webp: "image/webp" };

export function scaled(canvas: OffscreenCanvas, by: number, format: Format): OffscreenCanvas {
  if (by === 1 && format !== "jpg") return canvas;
  const made = new OffscreenCanvas(Math.max(1, Math.round(canvas.width * by)), Math.max(1, Math.round(canvas.height * by)));
  const pen = made.getContext("2d")!;
  // This format has no see-through parts, and black ones look broken.
  if (format === "jpg") {
    pen.fillStyle = "#ffffff";
    pen.fillRect(0, 0, made.width, made.height);
  }
  pen.imageSmoothingQuality = "high";
  // In halves, because one large step leaves out pixels.
  let [from, width]: [OffscreenCanvas, number] = [canvas, canvas.width];
  while (width / 2 > made.width) {
    const half = new OffscreenCanvas(Math.ceil(from.width / 2), Math.ceil(from.height / 2));
    const own = half.getContext("2d")!;
    own.imageSmoothingQuality = "high";
    own.drawImage(from, 0, 0, half.width, half.height);
    [from, width] = [half, half.width];
  }
  pen.drawImage(from, 0, 0, made.width, made.height);
  return made;
}

/** Bytes of the file as this web view would write it, or `null` if it cannot. The app's own encoder comes close. */
export async function weigh(canvas: OffscreenCanvas, format: Format, quality: number): Promise<number | null> {
  const blob = await canvas.convertToBlob({ type: TYPES[format], quality: quality / 100 });
  return blob.type === TYPES[format] ? blob.size : null;
}

/** The best quality and size that stay under a limit. Quality goes first, because nobody misses the last percent. */
export async function squeeze(canvas: OffscreenCanvas, format: Format, limit: number): Promise<{ quality: number; scale: number; bytes: number } | null> {
  for (const scale of [1, 0.75, 0.5, 0.35, 0.25]) {
    const made = scaled(canvas, scale, format);
    for (const quality of format === "png" ? [100] : [95, 88, 80, 70, 60]) {
      const bytes = await weigh(made, format, quality);
      if (bytes === null) return null;
      if (bytes <= limit * 0.92) return { quality, scale, bytes };
    }
  }
  return null;
}
