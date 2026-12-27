// The picture that is open, and everything that can be done to it. It outlives the page, so that going to the
// library and back loses nothing.

import type { Blend, Id as ClipId, ImageHit, LibraryClip } from "../lib/api";
import { address, call } from "../lib/bridge";
import { t, tn } from "../lib/i18n.svelte";
import { pictureOf } from "../lib/pictures";
import { app, attempt, toast } from "../lib/state.svelte";
import { Compositor } from "./compositor";
import { fitted, layoutOf } from "./draw";
import { dropDraft, keepDraft, readDraft } from "./drafts";
import { outerOf } from "./frame";
import * as geometry from "./geometry";
import { History } from "./history";
import { dataUrl, flatten, partOf } from "./output";
import { blobOf, maskOf, Pictures, type Source } from "./pictures";
import { filled } from "./pixels";
import { FRAME, imagesOf, make, newId, newSheet, read, write, type Credit, type Frame, type Id, type Item, type Picture, type Point, type Sheet, type Text } from "./sheet";
import { isDrawing, readStyles, restyled, sampleOf, toolOf, unitOf, type Drawing, type Styles, type Tool } from "./styles";

const recall = (name: string) => {
  try {
    return localStorage.getItem(`image.${name}`);
  } catch {
    return null;
  }
};
const remember = (name: string, value: string) => {
  try {
    localStorage.setItem(`image.${name}`, value);
  } catch {
    // The next start has the usual ones.
  }
};

export interface Options {
  /** Width of the eraser, on a screen of 1080 lines. */
  eraser: number;
  /** Takes away whole things instead of rubbing. */
  wholes: boolean;
  /** How much a line is smoothed, 0 to 1. */
  calm: number;
  /** Thickness follows the pressure or the speed. */
  varies: boolean;
  tolerance: number;
  everywhere: boolean;
  fill: string;
  snapping: boolean;
  /** Copies the picture after every change. */
  follow: boolean;
}
const OPTIONS: Options = { eraser: 40, wholes: false, calm: 0.45, varies: true, tolerance: 0.2, everywhere: false, fill: "#ff3b30", snapping: true, follow: false };

export type Panel = "library" | "online" | "stickers";
export const MARGIN = 44;
const DRAFT_AFTER = 1500;
const FOLLOW_AFTER = 700;

class Studio {
  sheet = $state.raw<Sheet | null>(null);
  chosen = $state.raw<ReadonlySet<Id>>(new Set());
  tool = $state<Tool>("select");
  styles = $state.raw<Styles>(readStyles(recall("styles")));
  options = $state.raw<Options>({ ...OPTIONS, ...JSON.parse(recall("options") ?? "{}") });
  /** The picture of the library that is changed, or `null` for a new one. */
  clip = $state<ClipId | null>(null);
  title = $state("");
  loading = $state(false);
  /** Shown until the real one is there. */
  preview = $state<string | null>(null);
  busy = $state<"copy" | "save" | null>(null);
  /** For a moment after something worked. */
  done = $state<"copy" | "save" | null>(null);
  /** The tool that goes on after a colour was picked. */
  returns = $state<Tool | null>(null);
  /** The text that is being typed. */
  typing = $state<Id | null>(null);
  /** A part of the picture that was marked. */
  area = $state.raw<Point[] | null>(null);
  crop = $state.raw<geometry.Rect | null>(null);
  /** Width to height that the crop keeps. */
  ratio = $state<number | null>(null);
  panel = $state<Panel | null>(recall("panel") as Panel | null);
  tab = $state<"look" | "layers">("look");
  sizing = $state<"picture" | "canvas" | null>(null);
  exporting = $state(false);
  /** Something that a key asked for and another part does. */
  asked = $state<"name" | "online" | null>(null);
  canUndo = $state(false);
  canRedo = $state(false);
  view = $state.raw({ x: 0, y: 0, zoom: 1 });
  room = $state.raw({ width: 0, height: 0 });
  /** What is carried from a panel onto the picture. */
  carried = $state.raw<{ picture: string; title: string; x: number; y: number } | null>(null);
  /** Goes up with everything that has to be drawn although the sheet is the same. */
  paints = $state(0);
  /** Last colour that was used from outside of the usual ones, newest first. */
  colours = $state.raw<string[]>(JSON.parse(recall("colours") ?? "[]"));

  readonly pictures = new Pictures();
  readonly compositor = new Compositor(this.pictures);
  #history = new History<Sheet | null>(null);
  #saved = $state.raw<Sheet | null>(null);
  #held: { items: Item[]; at: number } | null = null;
  #sent: { width: number; height: number } | null = null;
  #draft: ReturnType<typeof setTimeout> | undefined;
  #following: ReturnType<typeof setTimeout> | undefined;

  isChanged = $derived(this.sheet !== this.#saved);
  items = $derived(this.sheet?.items ?? []);
  picked = $derived(this.items.filter((item) => this.chosen.has(item.id)));
  only = $derived(this.picked.length === 1 ? this.picked[0] : null);
  unit = $derived(this.sheet ? unitOf(this.sheet) : 1);
  outer = $derived(this.sheet ? outerOf(this.sheet.frame, this.sheet.width, this.sheet.height) : null);
  /** What the tool that is in hand would make. */
  sample = $derived(isDrawing(this.tool) ? sampleOf(this.tool, this.styles, this.unit) : null);
  /** The picture under everything, that the light and the colours belong to when nothing is chosen. */
  ground = $derived(this.items.find((item): item is Picture => item.kind === "picture") ?? null);
  /** CSS pixels for each pixel of the picture. */
  get scale() {
    return this.view.zoom / devicePixelRatio;
  }
  get holds() {
    return !!this.#held;
  }

  // Opening --------------------------------------------------------------------------------------------

  #begin(sheet: Sheet, title: string, clip: ClipId | null, saved: boolean) {
    this.sheet = sheet;
    this.#history = new History<Sheet | null>(sheet);
    this.#saved = saved ? sheet : null;
    Object.assign(this, { title, clip, chosen: new Set(), area: null, crop: null, typing: null, canUndo: false, canRedo: false, loading: false, preview: null, tool: "select" });
    this.compositor.forget();
    this.#sent = null;
    this.fit();
    this.#tidy();
  }

  /** Puts a picture on a sheet of its own. It cannot be moved by accident. */
  #sheetOf(image: Id): Sheet {
    const { width, height } = this.pictures.source(image)!;
    return newSheet(width, height, null, [make("picture", { image, width, height, locked: true })]);
  }

  async openClip(clip: LibraryClip) {
    if (this.clip === clip.id && this.sheet) return;
    this.loading = true;
    this.sheet = null;
    this.clip = clip.id;
    this.title = clip.title;
    this.preview = pictureOf(clip, "clip-thumb");
    try {
      const saved = await call("image_document", { id: clip.id }).catch(() => null);
      const found = saved ? read(saved) : null;
      if (this.clip !== clip.id) return;
      if (found) {
        await Promise.all(Object.entries(found.images).map(([id, data]) => this.pictures.add(blobOf(data), id)));
        if (this.clip !== clip.id) return;
        this.#begin(found.sheet, clip.title, clip.id, true);
        if (found.damaged) toast(t("image.damaged"), { tone: "bad" });
        return;
      }
      const answer = await fetch(pictureOf(clip, "clip"));
      if (!answer.ok) throw { kind: "missing" };
      const image = await this.pictures.add(await answer.blob());
      if (this.clip !== clip.id) return;
      this.#begin(this.#sheetOf(image), clip.title, clip.id, true);
      if (saved) toast(t("image.unreadable"), { tone: "bad" });
    } catch (error) {
      Object.assign(this, { loading: false, clip: null, preview: null });
      attempt(Promise.reject("kind" in (error as object) ? error : { kind: "unsupported" }));
    }
  }

  openEmpty(width: number, height: number, background: string | null) {
    this.#begin(newSheet(width, height, background), "", null, true);
  }

  async openBlob(blob: Blob, title = "") {
    try {
      const image = await this.pictures.add(blob);
      this.#begin(this.#sheetOf(image), title, null, false);
    } catch {
      toast(t("image.cannotRead"), { tone: "bad" });
    }
  }

  async openClipboard() {
    const blob = await this.#fromClipboard();
    if (blob) await this.openBlob(blob);
    else toast(t("image.nothingToPaste"));
  }

  async openDraft(): Promise<boolean> {
    const draft = await readDraft();
    if (!draft?.sheet) return false;
    await Promise.all(draft.images.map(([id, blob]) => this.pictures.add(blob, id)));
    // The same way in as for a saved one, so that a broken draft does no harm.
    const found = read(JSON.stringify({ ...draft.sheet, images: Object.fromEntries(draft.images.map(([id]) => [id, "data:image/png,"])) }));
    if (!found) return false;
    this.#begin(found.sheet, draft.title, draft.clip && app.clipById.has(draft.clip) ? draft.clip : null, false);
    return true;
  }

  close() {
    clearTimeout(this.#draft);
    clearTimeout(this.#following);
    void dropDraft();
    this.sheet = this.#saved = null;
    this.#history = new History<Sheet | null>(null);
    Object.assign(this, { clip: null, title: "", chosen: new Set(), area: null, crop: null, typing: null, preview: null, loading: false });
    this.compositor.close();
    this.pictures.close();
  }

  // Changing -------------------------------------------------------------------------------------------

  #show(sheet: Sheet | null) {
    this.sheet = sheet;
    this.canUndo = this.#history.canUndo;
    this.canRedo = this.#history.canRedo;
    const there = new Set(sheet?.items.map((item) => item.id));
    if ([...this.chosen].some((id) => !there.has(id))) this.chosen = new Set([...this.chosen].filter((id) => there.has(id)));
  }

  change(sheet: Sheet, done = true) {
    if (sheet === this.sheet && !done) return;
    this.pictures.hurry = !done;
    this.#history.change(sheet, done);
    this.#show(sheet);
    if (done) this.#after();
  }
  /** Ends what was changed bit by bit, or takes it back. */
  settle(keep = true) {
    if (!this.#history.isOpen) return;
    this.#history.settle(keep);
    if (this.pictures.hurry) {
      this.pictures.hurry = false;
      // A quick look has to become a good one.
      for (const item of this.picked.length ? this.picked : this.ground ? [this.ground] : []) if (item.kind === "picture" && item.cuts.length) this.compositor.forget(item.id);
    }
    this.#show(this.#history.now);
    this.paints++;
    if (keep) this.#after();
  }
  undo() {
    this.#show(this.#history.undo());
    this.area = this.crop = null;
    this.#after();
  }
  redo() {
    this.#show(this.#history.redo());
    this.#after();
  }

  #after() {
    clearTimeout(this.#draft);
    this.#draft = setTimeout(() => void this.keep(), DRAFT_AFTER);
    clearTimeout(this.#following);
    if (this.options.follow) this.#following = setTimeout(() => void this.copyAll(true), FOLLOW_AFTER);
  }
  /** Until it is saved, it lies where the next start finds it. */
  async keep() {
    clearTimeout(this.#draft);
    const { sheet } = this;
    if (!sheet || !this.isChanged || (!sheet.items.length && !this.canUndo)) return void dropDraft();
    const images = await Promise.all([...imagesOf(sheet)].map(async (id) => [id, await this.pictures.blob(id)] as const));
    await keepDraft({ clip: this.clip, title: this.title, sheet, images: images.filter((one): one is readonly [Id, Blob] => !!one[1]).map(([id, blob]) => [id, blob]), at: Date.now() });
  }
  #tidy() {
    const sheets = this.#history.all().filter((sheet) => sheet !== null);
    const held = this.#held?.items.flatMap((item) => (item.kind === "picture" ? [item.image] : [])) ?? [];
    this.pictures.tidy(new Set([...sheets.flatMap((sheet) => [...imagesOf(sheet)]), ...held]), new Set(this.items.map((item) => item.id)));
  }

  /** Changes items by what they are now. */
  edit(ids: Iterable<Id>, how: (item: Item) => Item, done = true) {
    if (!this.sheet) return;
    const mine = new Set(ids);
    this.change({ ...this.sheet, items: this.sheet.items.map((item) => (mine.has(item.id) ? how(item) : item)) }, done);
  }
  /** Changes how the chosen things look, and what is drawn next with the same tool. */
  restyle(change: Partial<Item>, done = true) {
    if (!this.picked.length) {
      if (isDrawing(this.tool)) this.#style(this.tool, change);
      return;
    }
    this.edit(this.chosen, (item) => fitted(this.#allowed(item, change)), done);
    for (const tool of new Set(this.picked.map(toolOf))) if (tool) this.#style(tool, change);
  }
  /** Only what this kind of thing has. The main colour is called differently by lines and by forms. */
  #allowed(item: Item, change: Partial<Item>): Item {
    return { ...item, ...Object.fromEntries(Object.entries(change).filter(([name]) => name in item)) } as Item;
  }
  #style(tool: Drawing, change: Partial<Item>) {
    this.styles = restyled(this.styles, tool, change, this.unit);
    remember("styles", JSON.stringify(this.styles));
  }
  set(change: Partial<Options>) {
    this.options = { ...this.options, ...change };
    remember("options", JSON.stringify(this.options));
  }
  /** The main colour of whatever is in hand or chosen. */
  paint(color: string, done = true) {
    if (this.picked.length) {
      this.edit(this.chosen, (item) => ({ ...item, ...("stroke" in item && item.kind !== "bubble" && item.kind !== "picture" ? (item.stroke || !item.fill ? { stroke: color } : { fill: color }) : "color" in item ? { color } : {}) }) as Item, done);
      for (const tool of new Set(this.picked.map(toolOf))) if (tool) this.#style(tool, { color, stroke: color } as Partial<Item>);
    } else if (this.tool === "fill") this.set({ fill: color });
    else if (isDrawing(this.tool)) this.#style(this.tool, { color, stroke: color } as Partial<Item>);
    if (done) this.used(color);
  }
  used(color: string) {
    this.colours = [color, ...this.colours.filter((one) => one !== color)].slice(0, 8);
    remember("colours", JSON.stringify(this.colours));
  }

  // Tools and choosing ---------------------------------------------------------------------------------

  use(tool: Tool) {
    this.typing = null;
    this.returns = tool === "picker" && this.tool !== "picker" ? this.tool : null;
    if (tool !== "crop") this.crop = null;
    else if (this.sheet) {
      const { only } = this;
      if (only?.kind !== "picture" || only.turn) this.chosen = new Set();
      this.crop = only?.kind === "picture" && !only.turn ? { x: only.x, y: only.y, width: only.width, height: only.height } : { x: 0, y: 0, width: this.sheet.width, height: this.sheet.height };
      this.ratio = null;
    }
    if (tool !== "area" && tool !== "lasso") this.area = null;
    // A tool shows how the next thing will look, and that must not be mixed up with what is chosen.
    if (tool !== "select" && tool !== "crop" && tool !== "eraser" && tool !== "area" && tool !== "lasso" && tool !== "cutout") this.chosen = new Set();
    this.tool = tool;
    this.tab = "look";
  }

  /** With everything that belongs to the same group. */
  withGroup(ids: Iterable<Id>): Set<Id> {
    const mine = new Set(ids);
    const groups = new Set(this.items.filter((item) => mine.has(item.id) && item.group).map((item) => item.group));
    return new Set([...mine, ...this.items.filter((item) => item.group && groups.has(item.group)).map((item) => item.id)]);
  }
  choose(ids: Iterable<Id>, alone = false) {
    this.chosen = alone ? new Set(ids) : this.withGroup(ids);
  }
  chooseAll() {
    if (this.tool !== "select") this.use("select");
    this.chosen = new Set(this.items.filter((item) => !item.locked && !item.hidden).map((item) => item.id));
  }

  add(item: Item, choose = true) {
    if (!this.sheet) return;
    this.change({ ...this.sheet, items: [...this.sheet.items, item] });
    if (choose) this.choose([item.id]);
  }
  remove(ids: Iterable<Id> = this.chosen) {
    if (!this.sheet) return;
    const mine = new Set(ids);
    this.typing = null;
    this.change({ ...this.sheet, items: this.sheet.items.filter((item) => !mine.has(item.id)) });
  }
  nextNumber = () => Math.max(0, ...this.items.map((item) => (item.kind === "step" ? item.number : 0))) + 1;

  // Arranging ------------------------------------------------------------------------------------------

  nudge(x: number, y: number) {
    const movable = this.picked.filter((item) => !item.locked).map((item) => item.id);
    this.edit(movable, (item) => ({ ...item, x: item.x + x, y: item.y + y }));
  }
  order(to: "front" | "back" | "up" | "down") {
    if (this.sheet) this.change({ ...this.sheet, items: geometry.reordered(this.sheet.items, this.chosen, to) });
  }
  #move(by: Map<Id, Point>) {
    this.edit(by.keys(), (item) => {
      const [x, y] = by.get(item.id)!;
      return { ...item, x: Math.round(item.x + x), y: Math.round(item.y + y) };
    });
  }
  #boxes = () => new Map(this.picked.map((item) => [item.id, geometry.boxOf(item)]));
  align(side: geometry.Side) {
    if (this.sheet) this.#move(geometry.aligned(this.#boxes(), side, { x: 0, y: 0, width: this.sheet.width, height: this.sheet.height }));
  }
  spread = (way: "x" | "y") => this.#move(geometry.spread(this.#boxes(), way));
  group() {
    const group = newId();
    this.edit(this.chosen, (item) => ({ ...item, group }));
  }
  ungroup = () => this.edit(this.chosen, (item) => ({ ...item, group: null }));
  get isGrouped() {
    return this.picked.length > 1 && this.picked.every((item) => item.group && item.group === this.picked[0].group);
  }
  toggle(name: "hidden" | "locked", ids: Iterable<Id> = this.chosen) {
    const mine = new Set(ids);
    const on = !this.items.filter((item) => mine.has(item.id)).every((item) => item[name]);
    this.edit(mine, (item) => ({ ...item, [name]: on }));
  }
  flip(way: "x" | "y") {
    if (!this.sheet) return;
    if (!this.picked.length) return this.change(geometry.mirrored(this.sheet, way));
    const all = this.picked.map((item) => geometry.boxOf(item)).reduce((sum, box) => geometry.union(sum, box)!);
    const [cx, cy] = geometry.middle(all);
    this.edit(this.chosen, (item) => {
      const [x, y] = geometry.middle(item);
      const place = way === "x" ? { x: cx * 2 - x - item.width / 2, flipX: !item.flipX } : { y: cy * 2 - y - item.height / 2, flipY: !item.flipY };
      return { ...item, ...place, turn: geometry.upright(-item.turn) };
    });
  }
  quarter(way: 1 | -1) {
    if (!this.sheet) return;
    if (!this.picked.length) {
      this.change(geometry.quarter(this.sheet, way));
      return this.fit();
    }
    const all = this.picked.map((item) => geometry.boxOf(item)).reduce((sum, box) => geometry.union(sum, box)!);
    this.edit(this.chosen, (item) => {
      const [x, y] = geometry.turned(geometry.middle(item), geometry.middle(all), 90 * way);
      return { ...item, x: x - item.width / 2, y: y - item.height / 2, turn: geometry.upright(item.turn + 90 * way) };
    });
  }

  // The sheet ------------------------------------------------------------------------------------------

  resize(width: number, height: number) {
    if (!this.sheet) return;
    this.change({ ...geometry.enlarged(this.sheet, width, height), items: geometry.enlarged(this.sheet, width, height).items.map(fitted) });
    this.fit();
  }
  /** `anchor` says where the picture stays, 0 to 1 in both directions. */
  extend(width: number, height: number, [ax, ay]: Point, background: string | null) {
    if (!this.sheet) return;
    const { sheet } = this;
    this.change({ ...geometry.cropped(sheet, { x: (sheet.width - width) * ax, y: (sheet.height - height) * ay, width, height }), background });
    this.fit();
  }
  setBackground = (background: string | null, done = true) => this.sheet && this.change({ ...this.sheet, background }, done);
  setFrame(change: Partial<Frame> | null, done = true) {
    if (!this.sheet) return;
    const had = !!this.sheet.frame;
    this.change({ ...this.sheet, frame: change && { ...FRAME, ...this.sheet.frame, ...change } }, done);
    if (had !== !!change || change?.ratio !== undefined || change?.padding !== undefined || change?.bar) this.fit();
  }
  applyCrop() {
    const { crop, sheet, only } = this;
    if (!crop || !sheet) return;
    this.crop = null;
    if (only?.kind === "picture" && !only.turn) {
      const { x, y, width, height, crop: [left, top, right, bottom], flipX, flipY } = only;
      const [w, h] = [1 - left - right, 1 - top - bottom];
      let cuts = [(crop.x - x) / width, (crop.y - y) / height, (x + width - crop.x - crop.width) / width, (y + height - crop.y - crop.height) / height].map((share) => geometry.clamp(share, 0, 0.999));
      if (flipX) cuts = [cuts[2], cuts[1], cuts[0], cuts[3]];
      if (flipY) cuts = [cuts[0], cuts[3], cuts[2], cuts[1]];
      this.edit([only.id], (item) => ({ ...item, ...crop, crop: [left + cuts[0] * w, top + cuts[1] * h, right + cuts[2] * w, bottom + cuts[3] * h] }) as Item);
      this.tool = "select";
      return;
    }
    if (crop.width >= 1 && crop.height >= 1) this.change(geometry.cropped(sheet, crop));
    this.tool = "select";
    this.fit();
  }

  // Pictures -------------------------------------------------------------------------------------------

  /** Lays a picture on the sheet, as large as it is or as fits. */
  place(image: Id, change: Partial<Picture> = {}, at?: Point) {
    const source = this.pictures.source(image);
    if (!this.sheet || !source) return;
    const by = Math.min(1, (this.sheet.width * 0.8) / source.width, (this.sheet.height * 0.8) / source.height);
    const [width, height] = [Math.max(1, Math.round(source.width * by)), Math.max(1, Math.round(source.height * by))];
    const [cx, cy] = at ?? this.middle();
    if (this.tool !== "select") this.use("select");
    this.add(make("picture", { image, width, height, x: Math.round(cx - width / 2), y: Math.round(cy - height / 2), ...change }));
  }
  /** The middle of what can be seen of the sheet. */
  middle(): Point {
    const { width, height } = this.sheet!;
    const seen = geometry.common({ x: 0, y: 0, width, height }, { x: -this.view.x / this.scale, y: -this.view.y / this.scale, width: this.room.width / this.scale, height: this.room.height / this.scale });
    return seen ? geometry.middle(seen) : [width / 2, height / 2];
  }

  async addBlob(blob: Blob, change: Partial<Picture> = {}, at?: Point): Promise<boolean> {
    try {
      const image = await this.pictures.add(blob);
      if (!this.sheet) this.#begin(this.#sheetOf(image), change.name ?? "", null, false);
      else this.place(image, change, at);
      return true;
    } catch {
      toast(t("image.cannotRead"), { tone: "bad" });
      return false;
    }
  }
  /** From another program, a file or the internet. */
  async fetch(from: { type: "clipboard" } | { type: "file"; path: string } | { type: "url"; url: string }): Promise<Blob | null> {
    const found = await call("image_fetch", { from });
    if (!found) return null;
    const answer = await fetch(address(found));
    if (!answer.ok) throw { kind: "notFound" };
    return answer.blob();
  }
  async addFrom(from: { type: "file"; path: string } | { type: "url"; url: string }, change: Partial<Picture> = {}, at?: Point) {
    this.loading = true;
    const blob = await attempt(this.fetch(from));
    this.loading = false;
    if (blob) await this.addBlob(blob, change, at);
  }
  addHit(hit: ImageHit, at?: Point) {
    const credit: Credit = { author: hit.author, license: hit.license, source: hit.source, page: hit.pageUrl };
    return this.addFrom({ type: "url", url: hit.url }, { name: hit.title, credit }, at);
  }
  async addClip(clip: LibraryClip, at?: Point) {
    const answer = await fetch(pictureOf(clip, "clip")).catch(() => null);
    if (answer?.ok) await this.addBlob(await answer.blob(), { name: clip.title }, at);
    else toast(t("error.missing"), { tone: "bad" });
  }

  /** Fills what has the colour of this place, or gives a form its fill. */
  fill([x, y]: Point) {
    const { sheet, options } = this;
    if (!sheet || x < 0 || y < 0 || x >= sheet.width || y >= sheet.height) return;
    const under = geometry.itemAt(this.items, [x, y], 0, (item) => !item.locked && ("fill" in item || item.kind === "text" || item.kind === "step"));
    this.used(options.fill);
    if (under) return this.edit([under.id], (item) => ({ ...item, ...("fill" in item ? { fill: options.fill } : { color: options.fill }) }) as Item);
    const color = [1, 3, 5].map((at) => parseInt(options.fill.slice(at, at + 2), 16)) as [number, number, number];
    const mask = maskOf(this.compositor.canvas, [{ x: x / sheet.width, y: y / sheet.height, tolerance: options.tolerance, everywhere: options.everywhere }], 1, color);
    const { data } = mask.getContext("2d")!.getImageData(0, 0, mask.width, mask.height);
    const alpha = new Uint8ClampedArray(mask.width * mask.height);
    for (let at = 0; at < alpha.length; at++) alpha[at] = data[at * 4 + 3];
    const box = filled(alpha, mask.width, mask.height);
    if (!box) return;
    const part = new OffscreenCanvas(box.width, box.height);
    part.getContext("2d")!.drawImage(mask, -box.x, -box.y);
    this.add(make("picture", { ...box, image: this.pictures.put(part), name: t("image.filled") }), false);
  }
  /** Cuts a colour out of the picture under this place. */
  cutOut(point: Point) {
    const usable = (item: Item): item is Picture => item.kind === "picture" && (!this.chosen.size || this.chosen.has(item.id));
    const item = geometry.itemAt(this.items, point, 0, usable) as Picture | null;
    const source = item && this.pictures.source(item.image);
    if (!item || !source) return;
    const [x, y] = geometry.toLocal(item, point);
    const [left, top, right, bottom] = item.crop;
    const cut = { x: left + (x / item.width) * (1 - left - right), y: top + (y / item.height) * (1 - top - bottom), tolerance: this.options.tolerance, everywhere: this.options.everywhere };
    this.edit([item.id], (one) => ({ ...one, cuts: [...(one as Picture).cuts, cut] }) as Item);
    this.choose([item.id], true);
  }

  // A marked part --------------------------------------------------------------------------------------

  /** What a marked part is about: what is chosen, or everything under it. */
  #under(area: Point[]): Item[] {
    const box = geometry.around(area);
    return this.items.filter((item) => !item.hidden && !["hide", "spotlight", "magnifier"].includes(item.kind) && geometry.touch(geometry.boxOf(item), box) && (this.chosen.size ? this.chosen.has(item.id) : !item.locked || item.kind === "picture"));
  }
  async #areaPicture(): Promise<{ canvas: OffscreenCanvas; x: number; y: number } | null> {
    if (!this.area || !this.sheet) return null;
    return partOf(this.sheet, this.pictures, this.compositor.canvas, this.area, this.chosen.size ? this.chosen : null);
  }
  /** Takes the marked part out of what it lies on. */
  clearArea() {
    if (!this.area) return;
    const { area } = this;
    const mine = new Set(this.#under(area).map((item) => item.id));
    this.edit(mine, (item) => ({ ...item, holes: [...item.holes, geometry.holeIn(item, area, 0)] }));
  }
  /** Makes the marked part a thing of its own, on top of everything. */
  async lift(cut = true) {
    const part = await this.#areaPicture();
    const { area, sheet } = this;
    if (!part || !area || !sheet) return;
    const mine = cut ? new Set(this.#under(area).map((item) => item.id)) : new Set();
    const item = make("picture", { image: this.pictures.put(part.canvas), x: part.x, y: part.y, width: part.canvas.width, height: part.canvas.height, name: t("image.part") });
    this.change({ ...sheet, items: [...sheet.items.map((one) => (mine.has(one.id) ? { ...one, holes: [...one.holes, geometry.holeIn(one, area, 0)] } : one)), item] });
    this.use("select");
    this.choose([item.id]);
  }

  // The clipboard --------------------------------------------------------------------------------------

  #flash(what: "copy" | "save") {
    this.done = what;
    setTimeout(() => this.done === what && (this.done = null), 1600);
  }
  async #send(canvas: OffscreenCanvas) {
    const png = await dataUrl(canvas);
    this.#sent = { width: canvas.width, height: canvas.height };
    await call("image_copy", { png });
  }
  /** The whole picture as it is seen. */
  async copyAll(quiet = false) {
    if (!this.sheet || this.busy) return;
    this.busy = "copy";
    const worked = await attempt(this.#send(flatten(this.sheet, this.compositor)).then(() => true));
    this.busy = null;
    if (!worked) return;
    this.#held = null;
    if (!quiet) this.#flash("copy");
  }
  async copy() {
    if (this.area) {
      const part = await this.#areaPicture();
      this.#held = null;
      if (part && (await attempt(this.#send(part.canvas).then(() => true)))) this.#flash("copy");
      return;
    }
    if (!this.picked.length) return this.copyAll();
    this.#held = { items: this.picked, at: 0 };
    const box = this.picked.map((item) => geometry.boxOf(item)).reduce((sum, one) => geometry.union(sum, one)!);
    const part = this.sheet && partOf(this.sheet, this.pictures, this.compositor.canvas, null, this.chosen, box);
    if (part) await attempt(this.#send(part.canvas));
  }
  async cut() {
    await this.copy();
    if (this.area) this.clearArea();
    else if (this.picked.length) this.remove();
  }
  #copies(items: Item[], by: number): Item[] {
    const groups = new Map<Id, Id>();
    let number = this.nextNumber();
    return items.map((item) => ({
      ...item, id: newId(), x: item.x + by, y: item.y + by, locked: false,
      group: item.group && (groups.get(item.group) ?? groups.set(item.group, newId()).get(item.group)!),
      ...(item.kind === "step" ? { number: number++ } : {}),
    }) as Item);
  }
  #insert(items: Item[]) {
    if (!this.sheet) return;
    if (this.tool !== "select") this.use("select");
    this.change({ ...this.sheet, items: [...this.sheet.items, ...items] });
    this.choose(items.map((item) => item.id), true);
  }
  duplicate() {
    if (this.area) return void this.lift(false);
    if (this.picked.length) this.#insert(this.#copies(this.picked, Math.round(24 * this.unit)));
  }
  /** `event` has what the browser knows. Anything else is asked for. */
  async paste(event?: ClipboardEvent, at?: Point) {
    const file = [...(event?.clipboardData?.files ?? [])].find((one) => one.type.startsWith("image/"));
    const blob = file ?? (await this.#fromClipboard());
    if (blob && this.#held && this.#sent) {
      // It may be the picture of what was copied here a moment ago.
      const bitmap = await createImageBitmap(blob).catch(() => null);
      const same = bitmap?.width === this.#sent.width && bitmap.height === this.#sent.height;
      bitmap?.close();
      if (!same) this.#held = null;
    }
    if (this.#held && this.sheet) return this.#insert(this.#copies(this.#held.items, Math.round(24 * this.unit * ++this.#held.at)));
    if (blob) await this.addBlob(blob, {}, at);
    else toast(t("image.nothingToPaste"));
  }
  async #fromClipboard(): Promise<Blob | null> {
    return (await this.fetch({ type: "clipboard" }).catch(() => null)) ?? null;
  }

  // Saving ---------------------------------------------------------------------------------------------

  async save(asNew = false): Promise<LibraryClip | null> {
    const { sheet } = this;
    if (!sheet || this.busy) return null;
    this.busy = "save";
    const clip = await attempt(
      (async () => {
        const [png, images] = await Promise.all([dataUrl(flatten(sheet, this.compositor)), this.pictures.all(imagesOf(sheet))]);
        const id = asNew ? null : this.clip;
        return call("image_save", { id, png, document: write(sheet, images), asNew: asNew || !this.clip, title: this.title.trim() || null });
      })(),
    );
    this.busy = null;
    if (!clip) return null;
    this.clip = clip.id;
    this.title = clip.title;
    // What was changed meanwhile is still new.
    this.#saved = sheet;
    if (!this.isChanged) clearTimeout(this.#draft);
    if (!this.isChanged) void dropDraft();
    this.#flash("save");
    return clip;
  }

  // Looking --------------------------------------------------------------------------------------------

  fit() {
    const { outer, room } = this;
    if (!outer || !room.width) return;
    const [w, h] = [room.width - MARGIN * 2, room.height - MARGIN * 2];
    const zoom = Math.max(0.02, Math.min(1, (w * devicePixelRatio) / outer.width, (h * devicePixelRatio) / outer.height));
    const scale = zoom / devicePixelRatio;
    this.view = { zoom, x: Math.round((room.width - outer.width * scale) / 2 + outer.x * scale), y: Math.round((room.height - outer.height * scale) / 2 + outer.y * scale) };
  }
  /** Keeps what is at this place of the room where it is. */
  zoom(to: number, x = this.room.width / 2, y = this.room.height / 2) {
    const zoom = geometry.clamp(to, 0.02, 64);
    const by = zoom / this.view.zoom;
    this.view = { zoom, x: x - (x - this.view.x) * by, y: y - (y - this.view.y) * by };
  }
  pan(x: number, y: number) {
    this.view = { ...this.view, x: this.view.x + x, y: this.view.y + y };
  }

  show(panel: Panel | null) {
    this.panel = this.panel === panel ? null : panel;
    remember("panel", this.panel ?? "");
  }

  /** For the list of layers. */
  nameOf(item: Item): string {
    if (item.name) return item.name;
    if (item.kind === "text" || item.kind === "bubble") return item.text.trim().split("\n")[0] || t(`image.kind.${item.kind}`);
    if (item.kind === "step") return `${t("image.kind.step")} ${item.number}`;
    if (item.kind === "stroke") return t(`image.tool.${item.brush}`);
    if (item.kind === "shape") return t(`image.form.${item.form}`);
    if (item.kind === "line") return t(item.look === "line" ? "image.tool.line" : "image.tool.arrow");
    return t(`image.kind.${item.kind}`);
  }
  chosenName = $derived(this.picked.length > 1 ? tn("image.chosen", this.picked.length) : this.only ? this.nameOf(this.only) : "");
  setBlend = (blend: Blend) => this.edit(this.chosen, (item) => ({ ...item, blend }));
  /** The height that a text gets by what it says. */
  heightOf = (item: Text) => layoutOf(item, item.loose ? null : item.width).block.height;
}

export type { Source };
export const studio = new Studio();
