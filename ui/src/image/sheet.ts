// The document: a canvas with things on it that stay changeable. It is saved as text next to the picture, so
// it carries a version, and reading it must survive anything.

import type { Blend } from "../lib/api";

export type Id = string;
export type Point = [number, number];

export interface Shadow {
  blur: number;
  distance: number;
  color: string;
  opacity: number;
}

/** Something rubbed out of an item, in the space of `natural`. */
export interface Hole {
  natural: Point;
  points: number[];
  /** Width of the eraser. 0 stands for the area inside of the points. */
  size: number;
}

export interface Base {
  id: Id;
  name: string;
  /** Items with the same one are chosen and moved together. */
  group: Id | null;
  /** The corner of the box before it is turned around its middle. */
  x: number;
  y: number;
  width: number;
  height: number;
  /** Degrees. */
  turn: number;
  flipX: boolean;
  flipY: boolean;
  opacity: number;
  blend: Blend;
  hidden: boolean;
  locked: boolean;
  shadow: Shadow | null;
  holes: Hole[];
}

export interface Adjust {
  brightness: number;
  contrast: number;
  saturation: number;
  warmth: number;
  sharpen: number;
  blur: number;
  grey: boolean;
}
/** A colour that is cut out of a picture, starting where it was clicked. */
export interface Cut {
  /** Shares of the picture. */
  x: number;
  y: number;
  /** 0 to 1. */
  tolerance: number;
  /** Everywhere in the picture instead of only where it is connected. */
  everywhere: boolean;
}
export interface Credit {
  author: string | null;
  license: string | null;
  source: string;
  page: string;
}

export interface Picture extends Base {
  kind: "picture";
  image: Id;
  /** left, top, right, bottom as shares */
  crop: [number, number, number, number];
  corners: number;
  stroke: string | null;
  size: number;
  adjust: Adjust;
  cuts: Cut[];
  credit: Credit | null;
}
export type Brush = "pen" | "marker" | "highlighter";
export interface Stroke extends Base {
  kind: "stroke";
  brush: Brush;
  natural: Point;
  /** x, y and how thick, 0 to 1, one after the other. */
  points: number[];
  color: string;
  size: number;
}
export type Dash = "solid" | "dashed" | "dotted";
export const FORMS = ["rect", "ellipse", "triangle", "diamond", "hexagon", "star", "heart"] as const;
export type Form = (typeof FORMS)[number];
interface Filled {
  fill: string | null;
  stroke: string | null;
  size: number;
  dash: Dash;
}
export interface Shape extends Base, Filled {
  kind: "shape";
  form: Form;
  corners: number;
}
export interface Polygon extends Base, Filled {
  kind: "polygon";
  natural: Point;
  points: number[];
}
export const ARROWS = ["sharp", "solid", "open", "block", "hand", "double", "dot"] as const;
export type Arrow = (typeof ARROWS)[number];
export interface Line extends Base {
  kind: "line";
  look: Arrow | "line";
  natural: Point;
  /** Where it starts and ends. */
  points: [number, number, number, number];
  /** How far the middle is from the straight way, as a share of the length. */
  bend: number;
  color: string;
  size: number;
  dash: Dash;
}
export interface Words {
  text: string;
  font: string;
  weight: number;
  italic: boolean;
  /** Pixels. */
  letters: number;
  color: string;
  align: "start" | "center" | "end";
  outline: number;
  outlineColor: string;
  boxColor: string | null;
  letterSpacing: number;
  lineHeight: number;
}
export interface Text extends Base, Words {
  kind: "text";
  /** The box is as wide as the text. Otherwise the text goes on in the next line at its edge. */
  loose: boolean;
}
export const STEPS = ["circle", "square", "pin", "ring"] as const;
export interface Step extends Base {
  kind: "step";
  look: (typeof STEPS)[number];
  number: number;
  color: string;
}
export const BUBBLES = ["round", "box", "thought", "shout"] as const;
export interface Bubble extends Base, Words, Filled {
  kind: "bubble";
  look: (typeof BUBBLES)[number];
  /** Where it points, as shares of the box. */
  tail: Point;
}
export interface Hide extends Base {
  kind: "hide";
  look: "blur" | "pixels" | "cover";
  form: "rect" | "ellipse";
  /** 0 to 1. Even the least is more than can be read. */
  strength: number;
  color: string;
}
export interface Spotlight extends Base {
  kind: "spotlight";
  form: "rect" | "ellipse";
  corners: number;
  dim: number;
}
export interface Magnifier extends Base {
  kind: "magnifier";
  /** The middle of what it shows, from the middle of the glass, in pixels. */
  from: Point;
  zoom: number;
  color: string;
  size: number;
}
export interface Sticker extends Base {
  kind: "sticker";
  /** An emoji, or the name of a drawing in `stickers.ts` after a colon. */
  sign: string;
}

export type Item = Picture | Stroke | Shape | Polygon | Line | Text | Step | Bubble | Hide | Spotlight | Magnifier | Sticker;
export type Kind = Item["kind"];
export type Of<K extends Kind> = Extract<Item, { kind: K }>;

/** What is around the picture to make it look good. */
export interface Frame {
  /** Share of the longer side. */
  padding: number;
  /** One colour, or the two or three of a gradient. */
  colors: string[];
  angle: number;
  corners: number;
  shadow: number;
  bar: "none" | "light" | "dark";
  /** Width to height of the whole, or as it comes. */
  ratio: number | null;
}

export interface Sheet {
  version: number;
  width: number;
  height: number;
  /** `null` is see-through. */
  background: string | null;
  frame: Frame | null;
  /** The lowest first. */
  items: Item[];
}

export const VERSION = 1;
/** What a canvas may be. More than that, and web views give up. */
export const LARGEST = 16_384;
const MOST = 5000;

export const newId = () => crypto.randomUUID().slice(0, 13);

export const NO_ADJUST: Adjust = { brightness: 0, contrast: 0, saturation: 0, warmth: 0, sharpen: 0, blur: 0, grey: false };
export const isAdjusted = (adjust: Adjust) => Object.values(adjust).some(Boolean);

export const BASE: Omit<Base, "id"> = {
  name: "", group: null, x: 0, y: 0, width: 100, height: 100, turn: 0, flipX: false, flipY: false, opacity: 1, blend: "normal", hidden: false, locked: false, shadow: null, holes: [],
};
export const WORDS: Words = {
  text: "", font: "Inter Variable", weight: 700, italic: false, letters: 40, color: "#ff3b30", align: "start", outline: 0, outlineColor: "#ffffff", boxColor: null, letterSpacing: 0, lineHeight: 1.2,
};
const FILLED: Filled = { fill: null, stroke: "#ff3b30", size: 6, dash: "solid" };

/** An item of each kind with everything it has. New ones start from it, and it says what read ones lack. */
const USUAL: { [K in Kind]: Omit<Of<K>, "id"> } = {
  picture: { ...BASE, kind: "picture", image: "", crop: [0, 0, 0, 0], corners: 0, stroke: null, size: 8, adjust: NO_ADJUST, cuts: [], credit: null },
  stroke: { ...BASE, kind: "stroke", brush: "pen", natural: [100, 100], points: [], color: "#ff3b30", size: 8 },
  shape: { ...BASE, ...FILLED, kind: "shape", form: "rect", corners: 0 },
  polygon: { ...BASE, ...FILLED, kind: "polygon", natural: [100, 100], points: [] },
  line: { ...BASE, kind: "line", look: "sharp", natural: [100, 100], points: [0, 100, 100, 0], bend: 0, color: "#ff3b30", size: 8, dash: "solid" },
  text: { ...BASE, ...WORDS, kind: "text", loose: true },
  step: { ...BASE, kind: "step", look: "circle", number: 1, color: "#ff3b30" },
  bubble: { ...BASE, ...WORDS, ...FILLED, kind: "bubble", look: "round", tail: [0.2, 1.4], align: "center", color: "#101113", fill: "#ffffff", stroke: "#101113" },
  hide: { ...BASE, kind: "hide", look: "pixels", form: "rect", strength: 0.4, color: "#101113" },
  spotlight: { ...BASE, kind: "spotlight", form: "rect", corners: 12, dim: 0.6 },
  magnifier: { ...BASE, kind: "magnifier", from: [0, 0], zoom: 2, color: "#ffffff", size: 6 },
  sticker: { ...BASE, kind: "sticker", sign: "🔥" },
};
export const KINDS = Object.keys(USUAL) as Kind[];

export const make = <K extends Kind>(kind: K, change: Partial<Of<K>>): Of<K> => ({ ...USUAL[kind], id: newId(), ...change }) as unknown as Of<K>;

export const newSheet = (width: number, height: number, background: string | null = null, items: Item[] = []): Sheet => ({ version: VERSION, width, height, background, frame: null, items });

export const FRAME: Frame = { padding: 0.07, colors: ["#f9c635", "#ff7a45"], angle: 135, corners: 0.012, shadow: 0.5, bar: "none", ratio: null };

// Reading ----------------------------------------------------------------------------------------------

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
const isNumber = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);
const isColour = (value: unknown): value is string => typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value);
const clamp = (value: number, least: number, most: number) => Math.min(most, Math.max(least, value));

const BLENDS: Blend[] = ["normal", "add", "multiply", "screen", "overlay", "softLight", "lighten", "darken", "difference"];
/** Words that a field may hold. Anything else becomes the usual one. */
const CHOICES: Partial<Record<string, readonly unknown[]>> = {
  blend: BLENDS, dash: ["solid", "dashed", "dotted"], align: ["start", "center", "end"], brush: ["pen", "marker", "highlighter"],
  "shape.form": FORMS, "hide.form": ["rect", "ellipse"], "spotlight.form": ["rect", "ellipse"],
  "line.look": [...ARROWS, "line"], "step.look": STEPS, "bubble.look": BUBBLES, "hide.look": ["blur", "pixels", "cover"],
};
/** Fields that may be empty, with what they hold otherwise. */
const EMPTY = new Set(["group", "shadow", "stroke", "fill", "boxColor", "credit"]);
const RANGES: Record<string, [number, number]> = {
  opacity: [0, 1], strength: [0, 1], dim: [0, 1], zoom: [1, 12], letters: [1, 4000], lineHeight: [0.5, 4], letterSpacing: [-0.5, 2], size: [0, 2000], number: [0, 9999], corners: [0, 8192], outline: [0, 1], bend: [-2, 2], weight: [100, 900],
};
const numbers = (value: unknown, length?: number): value is number[] => Array.isArray(value) && value.every(isNumber) && (length === undefined || value.length === length);

function readShadow(value: unknown): Shadow | null {
  if (!isRecord(value)) return null;
  const { blur, distance, color, opacity } = value;
  return { blur: isNumber(blur) ? clamp(blur, 0, 500) : 12, distance: isNumber(distance) ? clamp(distance, -500, 500) : 4, color: isColour(color) ? color : "#000000", opacity: isNumber(opacity) ? clamp(opacity, 0, 1) : 0.5 };
}
const readHoles = (value: unknown): Hole[] =>
  (Array.isArray(value) ? value : []).filter((one): one is Hole => isRecord(one) && numbers(one.natural, 2) && numbers(one.points) && one.points.length >= 2 && one.points.length % 2 === 0 && isNumber(one.size) && one.size >= 0);
const readCuts = (value: unknown): Cut[] =>
  (Array.isArray(value) ? value : []).filter((one) => isRecord(one) && isNumber(one.x) && isNumber(one.y)).map((one) => ({ x: clamp(one.x, 0, 1), y: clamp(one.y, 0, 1), tolerance: isNumber(one.tolerance) ? clamp(one.tolerance, 0, 1) : 0.15, everywhere: one.everywhere === true }));

function readField(kind: Kind, name: string, value: unknown, usual: unknown): unknown {
  const choices = CHOICES[`${kind}.${name}`] ?? CHOICES[name];
  if (choices) return choices.includes(value) ? value : usual;
  if (name === "shadow") return readShadow(value);
  if (name === "holes") return readHoles(value);
  if (name === "cuts") return readCuts(value);
  if (name === "adjust") {
    if (!isRecord(value)) return NO_ADJUST;
    return Object.fromEntries(Object.entries(NO_ADJUST).map(([key, none]) => [key, typeof none === "boolean" ? value[key] === true : isNumber(value[key]) ? clamp(value[key], -1, 1) : none]));
  }
  if (name === "credit") return isRecord(value) && typeof value.source === "string" && typeof value.page === "string" ? { source: value.source, page: value.page, author: typeof value.author === "string" ? value.author : null, license: typeof value.license === "string" ? value.license : null } : null;
  if (value === null && EMPTY.has(name)) return null;
  if (name === "group") return typeof value === "string" ? value : null;
  if (typeof usual === "number") return isNumber(value) ? clamp(value, ...(RANGES[name] ?? [-1e6, 1e6])) : usual;
  if (typeof usual === "boolean") return typeof value === "boolean" ? value : usual;
  if (Array.isArray(usual)) return numbers(value, name === "points" && kind !== "line" ? undefined : usual.length) ? value : usual;
  if (/colou?r$|^(fill|stroke)$/i.test(name)) return isColour(value) ? value : usual;
  return typeof value === "string" ? value : usual;
}

/** Only the fields that are there, each with something that it may hold. */
export const tidied = (kind: Kind, fields: Record<string, unknown>): Partial<Item> =>
  Object.fromEntries(Object.entries(fields).filter(([name]) => name in USUAL[kind]).map(([name, value]) => [name, readField(kind, name, value, (USUAL[kind] as unknown as Record<string, unknown>)[name])])) as Partial<Item>;

function readItem(value: unknown, images: Set<Id>): Item | null {
  if (!isRecord(value) || !KINDS.includes(value.kind as Kind)) return null;
  const kind = value.kind as Kind;
  const item: Record<string, unknown> = { kind, id: typeof value.id === "string" && value.id ? value.id : newId() };
  for (const [name, usual] of Object.entries(USUAL[kind])) if (name !== "kind") item[name] = name in value ? readField(kind, name, value[name], usual) : usual;
  if ((item.width as number) < 0 || (item.height as number) < 0) return null;
  if (kind === "picture" && !images.has(item.image as Id)) return null;
  if (kind === "stroke" && ((item.points as number[]).length < 3 || (item.points as number[]).length % 3)) return null;
  if (kind === "polygon" && ((item.points as number[]).length < 6 || (item.points as number[]).length % 2)) return null;
  if (kind === "sticker" && !item.sign) return null;
  return item as unknown as Item;
}

function readFrame(value: unknown): Frame | null {
  if (!isRecord(value)) return null;
  const colors = (Array.isArray(value.colors) ? value.colors : []).filter(isColour).slice(0, 4);
  const share = (name: "padding" | "corners" | "shadow" | "angle", most: number) => (isNumber(value[name]) ? clamp(value[name] as number, 0, most) : FRAME[name]);
  return {
    padding: share("padding", 0.5), corners: share("corners", 0.2), shadow: share("shadow", 1), angle: share("angle", 360), colors: colors.length ? colors : FRAME.colors,
    bar: value.bar === "light" || value.bar === "dark" ? value.bar : "none", ratio: isNumber(value.ratio) && value.ratio > 0.1 && value.ratio < 10 ? value.ratio : null,
  };
}

export interface Saved {
  sheet: Sheet;
  /** Every picture in it, as a `data:` address. */
  images: Record<Id, string>;
  /** Parts could not be read and are gone. */
  damaged: boolean;
}

/** `null` if it cannot be used at all, also when a newer version of the app has written it. */
export function read(text: string): Saved | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (!isRecord(value) || !isNumber(value.version) || value.version < 1 || value.version > VERSION) return null;
  const { width, height } = value;
  if (!isNumber(width) || !isNumber(height) || width < 1 || height < 1 || width > LARGEST || height > LARGEST || !Array.isArray(value.items)) return null;
  const images = Object.fromEntries(Object.entries(isRecord(value.images) ? value.images : {}).filter((one): one is [Id, string] => typeof one[1] === "string" && one[1].startsWith("data:image/")));
  const known = new Set(Object.keys(images));
  const items: Item[] = [];
  const ids = new Set<Id>();
  for (const one of value.items.slice(0, MOST)) {
    const item = readItem(one, known);
    if (!item) continue;
    if (ids.has(item.id)) item.id = newId();
    ids.add(item.id);
    items.push(item);
  }
  const sheet: Sheet = { version: VERSION, width: Math.round(width), height: Math.round(height), background: isColour(value.background) ? value.background : null, frame: readFrame(value.frame), items };
  return { sheet, images, damaged: items.length !== value.items.length };
}

export const imagesOf = (sheet: Sheet) => new Set(sheet.items.flatMap((item) => (item.kind === "picture" ? [item.image] : [])));

/** Only with the pictures that are still used. */
export function write(sheet: Sheet, images: Record<Id, string>): string {
  const used = imagesOf(sheet);
  return JSON.stringify({ ...sheet, images: Object.fromEntries(Object.entries(images).filter(([id]) => used.has(id))) });
}
