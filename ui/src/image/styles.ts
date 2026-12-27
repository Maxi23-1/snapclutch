// How the next thing will look, for each tool. Sizes are kept for a screen of 1080 lines and grow with the
// picture, so that an arrow looks the same on every screenshot.

import { sized } from "./geometry";
import { BASE, make, tidied, type Item, type Kind, type Of, type Shadow, type Sheet } from "./sheet";

export const DRAWING = ["pen", "marker", "highlighter", "arrow", "line", "rect", "ellipse", "polygon", "text", "step", "bubble", "hide", "spotlight", "magnifier", "sticker"] as const;
export type Drawing = (typeof DRAWING)[number];
export const TOOLS = ["select", "area", "lasso", "crop", ...DRAWING, "eraser", "fill", "picker", "cutout"] as const;
export type Tool = (typeof TOOLS)[number];
export const isDrawing = (tool: Tool): tool is Drawing => (DRAWING as readonly string[]).includes(tool);

const RED = "#ff3b30";
export const SOFT: Shadow = { blur: 10, distance: 3, color: "#000000", opacity: 0.45 };

const KIND: Record<Drawing, Kind> = {
  pen: "stroke", marker: "stroke", highlighter: "stroke", arrow: "line", line: "line", rect: "shape", ellipse: "shape", polygon: "polygon", text: "text", step: "step", bubble: "bubble", hide: "hide", spotlight: "spotlight", magnifier: "magnifier", sticker: "sticker",
};
export const kindOf = (tool: Drawing) => KIND[tool];

type Style = Record<string, unknown>;
export type Styles = Record<Drawing, Style>;

export const STYLES: Styles = {
  pen: { brush: "pen", color: RED, size: 7 },
  marker: { brush: "marker", color: RED, size: 16 },
  highlighter: { brush: "highlighter", color: "#ffe500", size: 30, blend: "multiply" },
  arrow: { look: "sharp", color: RED, size: 9, shadow: SOFT },
  line: { look: "line", color: RED, size: 6 },
  rect: { form: "rect", stroke: RED, fill: null, size: 6, corners: 8, dash: "solid" },
  ellipse: { form: "ellipse", stroke: RED, fill: null, size: 6, dash: "solid" },
  polygon: { stroke: RED, fill: null, size: 6, dash: "solid" },
  text: { font: "Inter Variable", weight: 700, letters: 40, color: RED, outline: 0.35, outlineColor: "#ffffff" },
  step: { look: "circle", color: RED, width: 52, height: 52, shadow: SOFT },
  bubble: { look: "round", letters: 32, color: "#101113", fill: "#ffffff", stroke: "#101113", size: 4, align: "center", weight: 600 },
  hide: { look: "pixels", form: "rect", strength: 0.4, color: "#101113" },
  spotlight: { form: "rect", corners: 14, dim: 0.6 },
  magnifier: { zoom: 2, color: "#ffffff", size: 6, width: 260, height: 260, shadow: SOFT },
  sticker: { sign: "🔥", width: 120, height: 120 },
};
/** These take a new colour from each other, as if they were pens in one hand. */
const SHARED: Partial<Record<Drawing, "color" | "stroke">> = { pen: "color", marker: "color", arrow: "color", line: "color", rect: "stroke", ellipse: "stroke", polygon: "stroke", text: "color", step: "color" };
/** What a style holds. Everything else belongs to a single thing. */
const KEPT = ["brush", "look", "form", "color", "stroke", "fill", "size", "corners", "dash", "font", "weight", "italic", "letters", "align", "outline", "outlineColor", "boxColor", "letterSpacing", "lineHeight", "strength", "dim", "zoom", "opacity", "shadow", "sign"];

/** How much larger things are on this picture. */
export const unitOf = (sheet: Pick<Sheet, "width" | "height">) => Math.min(4, Math.max(0.4, Math.min(sheet.width, sheet.height) / 1080));

/** What the tool would make, in the size of the picture. */
export function sampleOf(tool: Drawing, styles: Styles, unit: number): Item {
  const item = make(KIND[tool], { ...styles[tool], id: `sample ${tool}` } as Partial<Of<Kind>>);
  const large = { ...item, ...sized(item, unit) } as Item;
  if (tool === "step" || tool === "magnifier" || tool === "sticker") return { ...large, width: Math.round(item.width * unit), height: Math.round(item.height * unit) };
  return large;
}

export function toolOf(item: Item): Drawing | null {
  if (item.kind === "stroke") return item.brush;
  if (item.kind === "line") return item.look === "line" ? "line" : "arrow";
  if (item.kind === "shape") return item.form === "ellipse" ? "ellipse" : "rect";
  return item.kind === "picture" ? null : item.kind;
}

/** Remembers how something was made to look. Sizes come as they are on the picture. */
export function restyled(styles: Styles, tool: Drawing, change: Partial<Item>, unit: number): Styles {
  const kept = Object.fromEntries(Object.entries({ ...change, ...sized({ ...BASE, ...change } as Item, 1 / unit) }).filter(([name]) => KEPT.includes(name) && name in change));
  // A blend belongs to the ground that it was chosen for.
  const next = { ...styles, [tool]: { ...styles[tool], ...kept } };
  const mine = SHARED[tool];
  const color = mine && (kept[mine] as string | null | undefined);
  if (color) for (const [other, name] of Object.entries(SHARED) as [Drawing, "color" | "stroke"][]) next[other] = { ...next[other], [name]: color };
  return next;
}

export function readStyles(text: string | null): Styles {
  let found: unknown = null;
  try {
    found = JSON.parse(text ?? "null");
  } catch {
    // Then the usual ones do.
  }
  if (typeof found !== "object" || found === null) return STYLES;
  return Object.fromEntries(DRAWING.map((tool) => {
    const own = (found as Record<string, unknown>)[tool];
    return [tool, { ...STYLES[tool], ...(typeof own === "object" && own !== null ? tidied(KIND[tool], Object.fromEntries(Object.entries(own).filter(([name]) => KEPT.includes(name)))) : {}) }];
  })) as Styles;
}
