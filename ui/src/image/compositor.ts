// Puts all items onto one canvas that is as large as the picture. Only what changed is drawn again. While one
// item is moved, what lies under and over it is kept as a picture of its own.

import { boundsOf, dependsOnGround, drawHoles, drawItem, enter, MIXES, sees, seenBy, type Pen } from "./draw";
import { common, middle, touch, union, whole, type Rect } from "./geometry";
import type { Pictures } from "./pictures";
import { formPath } from "./shapes";
import type { Hide, Item, Magnifier, Sheet, Shadow, Spotlight } from "./sheet";
import { drawHole } from "./strokes";

interface Sprite {
  item: Item;
  /** Without the shadow. The same canvas as `final` if there is none. */
  content: OffscreenCanvas;
  final: OffscreenCanvas;
  /** From the place of the item to the corner of the canvas. */
  x: number;
  y: number;
  used: number;
}
interface Pile {
  items: Item[];
  canvas: OffscreenCanvas;
}

const canvasOf = (width: number, height: number) => new OffscreenCanvas(Math.max(1, width), Math.max(1, height));
const penOf = (canvas: OffscreenCanvas) => canvas.getContext("2d")!;

/** What can change without drawing the item anew. */
const OUTSIDE = new Set(["x", "y", "opacity", "blend", "name", "group", "locked", "hidden"]);
const partOf = (value: number) => value - Math.floor(value);
function looksLike(a: Item, b: Item): boolean {
  if (a === b) return true;
  if (partOf(a.x) !== partOf(b.x) || partOf(a.y) !== partOf(b.y)) return false;
  return (Object.keys(b) as (keyof Item)[]).every((name) => OUTSIDE.has(name) || a[name] === b[name]);
}
/** A plain picture is drawn from its bitmap. Everything else is worth keeping. */
const isPlain = (item: Item) => item.kind === "picture" && !item.shadow && !item.holes.length && !item.corners && !item.stroke;

/** Bytes of all sprites together. */
const MOST = 400e6;
/** From how many items on a pile is worth its memory. */
const MANY = 4;

function cast(pen: Pen, shadow: Shadow) {
  pen.shadowColor = shadow.color + Math.round(shadow.opacity * 255).toString(16).padStart(2, "0");
  pen.shadowBlur = shadow.blur;
  pen.shadowOffsetY = shadow.distance;
}

/** A little noise that nobody else has, so that covered letters cannot be found by trying them out. */
let noise: OffscreenCanvas | null = null;
function noiseTile(): OffscreenCanvas {
  if (noise) return noise;
  noise = canvasOf(64, 64);
  const pen = penOf(noise);
  const tile = pen.createImageData(64, 64);
  crypto.getRandomValues(new Uint8Array(tile.data.buffer));
  for (let at = 0; at < tile.data.length; at += 4) {
    const light = tile.data[at] > 127 ? 255 : 0;
    tile.data.set([light, light, light, tile.data[at + 1] % 26], at);
  }
  pen.putImageData(tile, 0, 0);
  return noise;
}

export class Compositor {
  readonly canvas = canvasOf(1, 1);
  readonly #pen = penOf(this.canvas);
  readonly #pictures: Pictures;
  #shown: Sheet | null = null;
  #sprites = new Map<string, Sprite>();
  #bytes = 0;
  #uses = 0;
  #below: Pile | null = null;
  #above: Pile | null = null;
  /** The stretch that changed last time, to notice that something is being dragged. */
  #last = { from: -1, after: -1 };
  #veil: { key: string; canvas: OffscreenCanvas } | null = null;
  /** For making things smaller step by step. */
  #small = [canvasOf(1, 1), canvasOf(1, 1)];

  constructor(pictures: Pictures) {
    this.#pictures = pictures;
  }

  /** Brings the canvas up to date. Answers what changed on it. */
  update(sheet: Sheet): Rect | null {
    const before = this.#shown;
    if (before === sheet) return null;
    this.#shown = sheet;
    const all: Rect = { x: 0, y: 0, width: sheet.width, height: sheet.height };
    const items = sheet.items.filter((item) => !item.hidden);
    if (!before || before.width !== sheet.width || before.height !== sheet.height || before.background !== sheet.background) {
      if (this.canvas.width !== sheet.width || this.canvas.height !== sheet.height) [this.canvas.width, this.canvas.height] = [sheet.width, sheet.height];
      this.#below = this.#above = this.#veil = null;
      this.#compose(sheet, items, all, 0, items.length);
      this.#tidy(sheet);
      return all;
    }
    const old = before.items.filter((item) => !item.hidden);
    let from = 0;
    while (from < items.length && items[from] === old[from]) from++;
    let after = 0;
    while (after < items.length - from && after < old.length - from && items[items.length - 1 - after] === old[old.length - 1 - after]) after++;
    let dirty: Rect | null = null;
    const same = items.length === old.length;
    const look = (item: Item | undefined) => {
      if (!item) return;
      dirty = union(dirty, item.kind === "spotlight" ? all : boundsOf(item));
      // The lowest light draws the veil for all of them, so everything from there on is new.
      if (item.kind === "spotlight") from = Math.min(from, items.findIndex((one) => one.kind === "spotlight") >>> 0);
    };
    const start = from;
    for (let at = start; at < items.length - after; at++) if (!same || items[at] !== old[at]) look(items[at]);
    for (let at = start; at < old.length - after; at++) if (!same || items[at] !== old[at]) look(old[at]);
    dirty = dirty && common(whole(dirty), all);
    if (!dirty) return null;
    dirty = this.#spread(dirty, items, all);
    this.#compose(sheet, items, dirty, from, after);
    if (sheet.items.length !== before.items.length) this.#tidy(sheet);
    return dirty;
  }

  /** What is made of the ground around it has to be drawn whole, as soon as a part of that ground changes. */
  #spread(dirty: Rect, items: Item[], all: Rect): Rect {
    const seers = items.filter((item) => item.kind === "hide" || item.kind === "magnifier");
    for (let grew = true; grew; ) {
      grew = false;
      for (const item of seers) {
        const own = common(boundsOf(item), all);
        if (!own || !touch(own, dirty)) continue;
        const next = union(dirty, own)!;
        if (next.width !== dirty.width || next.height !== dirty.height) {
          dirty = next;
          grew = true;
        }
      }
    }
    return dirty;
  }

  #compose(sheet: Sheet, items: Item[], dirty: Rect, from: number, after: number) {
    const pen = this.#pen;
    const again = this.#last.from === from && this.#last.after === after && dirty.width * dirty.height > 0;
    this.#last = { from, after };
    let start = 0;
    let end = items.length;
    const fits = (pile: Pile | null, part: Item[]) => !!pile && pile.items.length <= part.length && pile.items.every((item, at) => item === part[at]);
    const lower = items.slice(0, from);
    if (!fits(this.#below, lower)) this.#below = null;
    if (again && from >= MANY && this.#below?.items.length !== from) this.#below = this.#pile(sheet, items, lower, this.#below?.canvas, true);
    if (this.#below) start = this.#below.items.length;
    const upper = items.slice(items.length - after);
    if (this.#above && (this.#above.items.length !== upper.length || !fits(this.#above, upper))) this.#above = null;
    if (again && after >= MANY && !this.#above && !upper.some(dependsOnGround)) this.#above = this.#pile(sheet, items, upper, undefined, false);
    if (this.#above) end = items.length - after;

    const { x, y, width, height } = dirty;
    pen.save();
    pen.beginPath();
    pen.rect(x, y, width, height);
    pen.clip();
    if (this.#below) {
      pen.globalCompositeOperation = "copy";
      pen.drawImage(this.#below.canvas, x, y, width, height, x, y, width, height);
      pen.globalCompositeOperation = "source-over";
    } else this.#ground(pen, sheet, dirty);
    this.#draw(pen, this.canvas, items, items.slice(start, end), dirty);
    if (this.#above) pen.drawImage(this.#above.canvas, x, y, width, height, x, y, width, height);
    pen.restore();
  }

  #ground(pen: Pen, sheet: Sheet, { x, y, width, height }: Rect) {
    pen.clearRect(x, y, width, height);
    if (!sheet.background) return;
    pen.fillStyle = sheet.background;
    pen.fillRect(x, y, width, height);
  }

  #pile(sheet: Sheet, all: Item[], items: Item[], canvas: OffscreenCanvas | undefined, ground: boolean): Pile {
    const made = canvas ?? canvasOf(sheet.width, sheet.height);
    const pen = penOf(made);
    const room = { x: 0, y: 0, width: sheet.width, height: sheet.height };
    pen.save();
    if (ground) this.#ground(pen, sheet, room);
    else pen.clearRect(0, 0, room.width, room.height);
    this.#draw(pen, made, all, items, room);
    pen.restore();
    return { items, canvas: made };
  }

  /** Draws a part of `all`. */
  #draw(pen: Pen, canvas: OffscreenCanvas, all: Item[], items: Item[], dirty: Rect) {
    const lights = all.filter((item) => item.kind === "spotlight");
    for (const item of items) {
      if (item.kind === "spotlight") {
        // One veil with all the lights in it.
        if (item === lights[0]) pen.drawImage(this.#veiled(lights, canvas), 0, 0);
        continue;
      }
      if (!touch(boundsOf(item), dirty)) continue;
      if (item.kind === "hide") this.#hide(pen, canvas, item);
      else if (item.kind === "magnifier") this.#magnify(pen, canvas, item);
      else {
        pen.globalAlpha = item.opacity;
        pen.globalCompositeOperation = MIXES[item.blend];
        if (isPlain(item)) drawItem(pen, item, this.#pictures);
        else {
          const sprite = this.#sprite(item);
          pen.drawImage(sprite.final, Math.floor(item.x) + sprite.x, Math.floor(item.y) + sprite.y);
        }
        pen.globalAlpha = 1;
        pen.globalCompositeOperation = "source-over";
      }
    }
  }

  #sprite(item: Item): Sprite {
    const before = this.#sprites.get(item.id);
    if (before && looksLike(before.item, item)) {
      before.used = ++this.#uses;
      return before;
    }
    const box = boundsOf(item);
    const content = canvasOf(box.width, box.height);
    const pen = penOf(content);
    pen.translate(-box.x, -box.y);
    drawItem(pen, item, this.#pictures);
    drawHoles(pen, item);
    const sprite: Sprite = { item, content, final: content, x: box.x - Math.floor(item.x), y: box.y - Math.floor(item.y), used: ++this.#uses };
    if (item.shadow) {
      sprite.final = canvasOf(box.width, box.height);
      this.#shade(sprite, item.shadow);
    }
    if (before) this.#bytes -= weigh(before);
    this.#sprites.set(item.id, sprite);
    this.#bytes += weigh(sprite);
    if (this.#bytes > MOST) {
      for (const [id, one] of [...this.#sprites].sort((a, b) => a[1].used - b[1].used)) {
        if (this.#bytes < MOST * 0.7 || one === sprite) break;
        this.#sprites.delete(id);
        this.#bytes -= weigh(one);
      }
    }
    return sprite;
  }
  #shade(sprite: Sprite, shadow: Shadow) {
    const pen = penOf(sprite.final);
    pen.clearRect(0, 0, sprite.final.width, sprite.final.height);
    pen.save();
    cast(pen, shadow);
    pen.drawImage(sprite.content, 0, 0);
    pen.restore();
  }

  /**
   * Destroys what is under it. Each block becomes one colour with a little noise, and from there there is no way
   * back: also the soft look is made of the blocks, never of the picture.
   */
  #hide(pen: Pen, canvas: OffscreenCanvas, item: Hide) {
    const box = common(whole({ ...boundsOf(item) }), { x: 0, y: 0, width: canvas.width, height: canvas.height });
    if (!box) return;
    const path = formPath(item.form, item.width, item.height);
    pen.save();
    if (item.look === "cover") {
      enter(pen, item);
      pen.fillStyle = item.color;
      pen.fill(path);
      return pen.restore();
    }
    const block = blockOf(item, canvas);
    const [across, down] = [Math.max(1, Math.round(box.width / block)), Math.max(1, Math.round(box.height / block))];
    const small = this.#shrink(canvas, box, across, down);
    const tiny = penOf(small);
    tiny.globalCompositeOperation = "source-atop";
    tiny.drawImage(noiseTile(), (item.id.charCodeAt(0) % 8) * -1, (item.id.charCodeAt(1) % 8) * -1);
    if (across > 60 || down > 60) {
      tiny.fillStyle = tiny.createPattern(noiseTile(), "repeat")!;
      tiny.fillRect(0, 0, across, down);
    }
    tiny.globalCompositeOperation = "source-over";
    pen.save();
    enter(pen, item);
    pen.clip(path);
    // Back to the picture, but the clip stays.
    pen.setTransform(1, 0, 0, 1, 0, 0);
    // Nothing of the ground may shine through where the blocks are see-through.
    pen.clearRect(box.x, box.y, box.width, box.height);
    if (item.look === "pixels") {
      pen.imageSmoothingEnabled = false;
      pen.drawImage(small, 0, 0, across, down, box.x, box.y, box.width, box.height);
    } else {
      const soft = this.#enlarge(small, across, down, box);
      pen.imageSmoothingEnabled = true;
      pen.imageSmoothingQuality = "high";
      pen.drawImage(soft.canvas, 0, 0, soft.width, soft.height, box.x, box.y, box.width, box.height);
    }
    pen.restore();
    pen.restore();
  }

  /** Halves again and again, so that every pixel counts for its block. */
  #shrink(canvas: OffscreenCanvas, box: Rect, width: number, height: number): OffscreenCanvas {
    let [from, sx, sy, w, h]: [OffscreenCanvas, number, number, number, number] = [canvas, box.x, box.y, box.width, box.height];
    let turn = 0;
    do {
      const [nw, nh] = [Math.max(width, Math.ceil(w / 2)), Math.max(height, Math.ceil(h / 2))];
      const to = this.#small[turn];
      if (to.width < nw || to.height < nh) [to.width, to.height] = [Math.max(to.width, nw), Math.max(to.height, nh)];
      const pen = penOf(to);
      pen.clearRect(0, 0, to.width, to.height);
      pen.imageSmoothingEnabled = true;
      pen.drawImage(from, sx, sy, w, h, 0, 0, nw, nh);
      [from, sx, sy, w, h] = [to, 0, 0, nw, nh];
      turn = 1 - turn;
    } while (w > width || h > height);
    return from;
  }
  /** Soft steps instead of hard ones. */
  #enlarge(small: OffscreenCanvas, width: number, height: number, box: Rect) {
    let [from, w, h] = [small, width, height];
    for (let step = 0; step < 3 && w * 2 < box.width; step++) {
      const to = canvasOf(w * 2, h * 2);
      const pen = penOf(to);
      pen.imageSmoothingQuality = "high";
      // Half a block off to each side evens out the steps.
      for (const [at, [dx, dy]] of [[-1, -1], [1, -1], [-1, 1], [1, 1]].entries()) {
        pen.globalAlpha = 1 / (at + 1);
        pen.drawImage(from, 0, 0, w, h, dx * 0.9, dy * 0.9, w * 2, h * 2);
      }
      // The edges moved in and have to be closed again.
      pen.globalAlpha = 1;
      pen.globalCompositeOperation = "destination-over";
      pen.drawImage(from, 0, 0, w, h, -2, -2, w * 2 + 4, h * 2 + 4);
      [from, w, h] = [to, w * 2, h * 2];
    }
    return { canvas: from, width: w, height: h };
  }

  #veiled(lights: Spotlight[], canvas: OffscreenCanvas): OffscreenCanvas {
    const key = JSON.stringify([canvas.width, canvas.height, lights.map(({ x, y, width, height, turn, form, corners, dim }) => [x, y, width, height, turn, form, corners, dim])]);
    if (this.#veil?.key === key) return this.#veil.canvas;
    const made = this.#veil?.canvas ?? canvasOf(canvas.width, canvas.height);
    const pen = penOf(made);
    pen.globalCompositeOperation = "copy";
    pen.fillStyle = `rgb(6 7 9 / ${lights[0].dim})`;
    pen.fillRect(0, 0, made.width, made.height);
    pen.globalCompositeOperation = "destination-out";
    pen.fillStyle = "#000";
    for (const light of lights) {
      pen.save();
      enter(pen, light);
      pen.fill(formPath(light.form, light.width, light.height, light.corners));
      pen.restore();
    }
    pen.globalCompositeOperation = "source-over";
    this.#veil = { key, canvas: made };
    return made;
  }

  #magnify(pen: Pen, canvas: OffscreenCanvas, item: Magnifier) {
    const seen = seenBy(item);
    const [cx, cy] = middle(item);
    const [sx, sy] = middle(seen);
    const [large, small] = [item.width / 2, seen.width / 2];
    const far = Math.hypot(item.from[0], item.from[1]);
    const line = Math.max(1, item.size * 0.5);
    // What it shows is taken before anything of it is drawn over it.
    const [glass] = this.#small;
    const [w, h] = [Math.ceil(item.width), Math.ceil(item.height)];
    if (glass.width < w || glass.height < h) [glass.width, glass.height] = [Math.max(glass.width, w), Math.max(glass.height, h)];
    const inner = penOf(glass);
    inner.clearRect(0, 0, glass.width, glass.height);
    inner.imageSmoothingEnabled = true;
    inner.imageSmoothingQuality = "high";
    inner.drawImage(canvas, seen.x, seen.y, seen.width, seen.height, 0, 0, w, h);
    pen.save();
    pen.globalAlpha = item.opacity;
    pen.strokeStyle = item.color;
    pen.lineWidth = line;
    if (far > large * 0.3 + small) {
      pen.beginPath();
      if (far > large - small) {
        // Two lines that touch both circles.
        const [angle, side] = [Math.atan2(sy - cy, sx - cx), Math.acos(Math.min(1, (large - small) / far))];
        for (const way of [side, -side]) {
          pen.moveTo(cx + Math.cos(angle + way) * large, cy + Math.sin(angle + way) * large);
          pen.lineTo(sx + Math.cos(angle + way) * small, sy + Math.sin(angle + way) * small);
        }
      }
      pen.moveTo(sx + small, sy);
      pen.arc(sx, sy, small, 0, 7);
      pen.stroke();
    }
    pen.save();
    if (item.shadow) {
      cast(pen, item.shadow);
      pen.beginPath();
      pen.arc(cx, cy, large, 0, 7);
      pen.fillStyle = item.color;
      pen.fill();
    }
    pen.restore();
    pen.beginPath();
    pen.ellipse(cx, cy, large, item.height / 2, 0, 0, 7);
    pen.save();
    pen.clip();
    pen.clearRect(item.x - 1, item.y - 1, item.width + 2, item.height + 2);
    pen.drawImage(glass, 0, 0, w, h, item.x, item.y, item.width, item.height);
    pen.restore();
    pen.lineWidth = item.size;
    pen.stroke();
    pen.restore();
  }

  /** Rubs out on the canvas at once. The items get their holes when the hand lets go. */
  erase(items: Item[], points: [number, number][], size: number): Rect | null {
    const sheet = this.#shown;
    if (!sheet) return null;
    const flat = points.flat();
    const xs = points.map((point) => point[0]);
    const ys = points.map((point) => point[1]);
    let dirty: Rect = { x: Math.min(...xs) - size, y: Math.min(...ys) - size, width: Math.max(...xs) - Math.min(...xs) + size * 2, height: Math.max(...ys) - Math.min(...ys) + size * 2 };
    const rubbed = new Map(items.filter((item) => !sees(item)).map((item) => [item, isPlain(item) ? this.#asSprite(item) : item]));
    for (const item of rubbed.values()) {
      const sprite = this.#sprite(item);
      const pen = penOf(sprite.content);
      pen.save();
      pen.setTransform(1, 0, 0, 1, -(Math.floor(item.x) + sprite.x), -(Math.floor(item.y) + sprite.y));
      pen.globalCompositeOperation = "destination-out";
      drawHole(pen, flat, size, [1, 1]);
      pen.restore();
      if (item.shadow) {
        this.#shade(sprite, item.shadow);
        dirty = union(dirty, boundsOf(item))!;
      }
    }
    const all: Rect = { x: 0, y: 0, width: sheet.width, height: sheet.height };
    const inside = common(whole(dirty), all);
    if (!inside) return null;
    this.#below = this.#above = null;
    const shown = sheet.items.filter((item) => !item.hidden).map((item) => rubbed.get(item) ?? item);
    this.#last = { from: -1, after: -1 };
    this.#compose(sheet, shown, this.#spread(inside, shown, all), 0, 0);
    return inside;
  }
  /** Looks up the sprite instead of the bitmap, because that one is whole. */
  #asSprite = (item: Item): Item => ({ ...item, holes: this.#touched });
  readonly #touched: Item["holes"] = [{ natural: [1, 1], points: [-9, -9], size: 0 }];

  /** The sprite already looks like the item with its new holes, so that it is not drawn again. */
  adopt(item: Item) {
    const sprite = this.#sprites.get(item.id);
    if (sprite) sprite.item = item;
  }
  /** Draws it anew, because a font or a picture has arrived. */
  forget(id?: string) {
    const one = id && this.#sprites.get(id);
    if (one) {
      this.#sprites.delete(id);
      this.#bytes -= weigh(one);
    } else if (!id) {
      this.#sprites.clear();
      this.#bytes = 0;
    }
    this.#shown = null;
  }

  /** The colour at a place, or `null` where there is nothing. */
  colourAt(x: number, y: number): string | null {
    if (x < 0 || y < 0 || x >= this.canvas.width || y >= this.canvas.height) return null;
    // Reading from the canvas itself again and again makes the browser take it off the graphics card for good.
    const one = penOf(canvasOf(1, 1));
    one.drawImage(this.canvas, -Math.floor(x), -Math.floor(y));
    const [r, g, b, alpha] = one.getImageData(0, 0, 1, 1).data;
    return alpha < 8 ? null : "#" + [r, g, b].map((part) => part.toString(16).padStart(2, "0")).join("");
  }

  #tidy(sheet: Sheet) {
    const there = new Set(sheet.items.map((item) => item.id));
    for (const [id, sprite] of this.#sprites) {
      if (there.has(id)) continue;
      this.#sprites.delete(id);
      this.#bytes -= weigh(sprite);
    }
  }

  /** Gives back what is only needed while something moves. */
  rest() {
    this.#below = this.#above = null;
    this.#last = { from: -1, after: -1 };
    this.#small.forEach((canvas) => (canvas.width = canvas.height = 1));
  }
  close() {
    this.rest();
    this.forget();
    this.#veil = null;
    this.canvas.width = this.canvas.height = 1;
  }
}
const weigh = ({ content, final }: Sprite) => content.width * content.height * (final === content ? 4 : 8);

/** How large the blocks are. They grow with the area, so that no line of text is more than two blocks high. */
export function blockOf(item: Pick<Hide, "width" | "height" | "strength">, canvas: { width: number; height: number }): number {
  const least = Math.max(12, Math.min(canvas.width, canvas.height) / 64);
  const shorter = Math.min(item.width, item.height);
  return Math.max(least, Math.min(shorter / 2, least * (1 + item.strength * 4)));
}
