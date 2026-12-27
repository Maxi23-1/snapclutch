// The pictures that lie on the sheet, by their id: as they came, as bitmaps to draw, and changed by what was
// set for them.

import { drawAdjusted } from "./adjust";
import { similar } from "./pixels";
import { isAdjusted, newId, type Cut, type Id, type Picture } from "./sheet";

export type Source = ImageBitmap | OffscreenCanvas;
interface Kept {
  source: Source;
  /** As it was read. Made here once it is needed for something that was drawn here. */
  blob: Blob | null;
}
interface Developed {
  key: string;
  canvas: OffscreenCanvas;
  used: number;
}

/** While a slider moves, finding a colour in a smaller picture is enough. */
const QUICK = 900;

export function blobOf(data: string): Blob {
  const comma = data.indexOf(",");
  const bytes = atob(data.slice(comma + 1));
  const made = new Uint8Array(bytes.length);
  for (let at = 0; at < bytes.length; at++) made[at] = bytes.charCodeAt(at);
  return new Blob([made], { type: data.slice(5, data.indexOf(";")) });
}
export const dataOf = (blob: Blob) =>
  new Promise<string>((done, fail) => {
    const reader = new FileReader();
    reader.onload = () => done(reader.result as string);
    reader.onerror = () => fail(reader.error);
    reader.readAsDataURL(blob);
  });

export class Pictures {
  #kept = new Map<Id, Kept>();
  #developed = new Map<Id, Developed>();
  #masks = new Map<Id, { key: string; canvas: OffscreenCanvas }>();
  #uses = 0;
  /** The hand has not let go yet. */
  hurry = false;

  async add(blob: Blob, id = newId()): Promise<Id> {
    this.#kept.set(id, { source: await createImageBitmap(blob), blob });
    return id;
  }
  put(source: Source, id = newId()): Id {
    this.#kept.set(id, { source, blob: null });
    return id;
  }
  has = (id: Id) => this.#kept.has(id);
  source = (id: Id): Source | null => this.#kept.get(id)?.source ?? null;

  async blob(id: Id): Promise<Blob | null> {
    const kept = this.#kept.get(id);
    if (!kept) return null;
    if (kept.blob) return kept.blob;
    const canvas = new OffscreenCanvas(kept.source.width, kept.source.height);
    canvas.getContext("2d")!.drawImage(kept.source, 0, 0);
    return (kept.blob = await canvas.convertToBlob({ type: "image/png" }));
  }
  async all(ids: Iterable<Id>): Promise<Record<Id, string>> {
    const found = await Promise.all([...ids].map(async (id) => [id, await this.blob(id)] as const));
    return Object.fromEntries(await Promise.all(found.filter((one): one is readonly [Id, Blob] => one[1] !== null).map(async ([id, blob]) => [id, await dataOf(blob)] as const)));
  }

  /** The picture with its own light and without the colours that were cut out. */
  develop(item: Picture): Source | null {
    const kept = this.#kept.get(item.image);
    if (!kept) return null;
    if (!isAdjusted(item.adjust) && !item.cuts.length) {
      this.#developed.delete(item.id);
      return kept.source;
    }
    const key = JSON.stringify([item.image, item.adjust, item.cuts, item.cuts.length > 0 && this.hurry]);
    const before = this.#developed.get(item.id);
    if (before?.key === key) {
      before.used = ++this.#uses;
      return before.canvas;
    }
    const { width, height } = kept.source;
    const canvas = before?.canvas.width === width && before.canvas.height === height ? before.canvas : new OffscreenCanvas(width, height);
    const pen = canvas.getContext("2d")!;
    pen.globalCompositeOperation = "copy";
    if (isAdjusted(item.adjust)) drawAdjusted(pen, kept.source, item.adjust);
    else pen.drawImage(kept.source, 0, 0);
    if (item.cuts.length) {
      pen.globalCompositeOperation = "destination-out";
      pen.imageSmoothingEnabled = true;
      pen.drawImage(this.#mask(item, kept.source), 0, 0, width, height);
    }
    pen.globalCompositeOperation = "source-over";
    this.#developed.set(item.id, { key, canvas, used: ++this.#uses });
    if (this.#developed.size > 12) {
      const [oldest] = [...this.#developed].sort((a, b) => a[1].used - b[1].used);
      this.#developed.delete(oldest[0]);
    }
    return canvas;
  }

  #mask(item: Picture, source: Source): OffscreenCanvas {
    const by = this.hurry ? Math.min(1, QUICK / Math.max(source.width, source.height)) : 1;
    const key = JSON.stringify([item.image, item.cuts, by]);
    const before = this.#masks.get(item.id);
    if (before?.key === key) return before.canvas;
    const canvas = maskOf(source, item.cuts, by);
    this.#masks.set(item.id, { key, canvas });
    return canvas;
  }

  /** Forgets what neither the sheet nor its history uses any more. */
  tidy(images: ReadonlySet<Id>, items: ReadonlySet<Id>) {
    for (const [id, kept] of this.#kept) {
      if (images.has(id)) continue;
      if (kept.source instanceof ImageBitmap) kept.source.close();
      this.#kept.delete(id);
    }
    for (const id of this.#developed.keys()) if (!items.has(id)) this.#developed.delete(id);
    for (const id of this.#masks.keys()) if (!items.has(id)) this.#masks.delete(id);
  }

  /** Only what can be made again. */
  rest() {
    this.#developed.clear();
    this.#masks.clear();
  }
  close() {
    this.rest();
    this.tidy(new Set(), new Set());
  }
}

/** Opaque where one of the colours is. */
export function maskOf(source: Source, cuts: Cut[], by = 1, color: [number, number, number] = [0, 0, 0]): OffscreenCanvas {
  const [width, height] = [Math.max(1, Math.round(source.width * by)), Math.max(1, Math.round(source.height * by))];
  const canvas = new OffscreenCanvas(width, height);
  const pen = canvas.getContext("2d", { willReadFrequently: true })!;
  pen.drawImage(source, 0, 0, width, height);
  const picture = pen.getImageData(0, 0, width, height);
  const { data } = picture;
  const masks = cuts.map((cut) => similar(data, width, height, cut));
  const [r, g, b] = color;
  for (let at = 0; at < width * height; at++) {
    let most = 0;
    for (const mask of masks) if (mask[at] > most) most = mask[at];
    const to = at * 4;
    data[to] = r;
    data[to + 1] = g;
    data[to + 2] = b;
    data[to + 3] = most;
  }
  pen.putImageData(picture, 0, 0);
  return canvas;
}
