// Titles, drawn on a 2D canvas: for the preview, and as pictures for the export.

import type { PictureClip, TextContent } from "../lib/api";
import { PLAIN, hasWeights } from "./fonts";
import { EASES } from "./scene";

type Pen = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;
type Canvas = { width: number; height: number };

/** Text goes on in the next line before it would touch the edges, as a share of the canvas. */
const WIDEST = 0.92;
/** Joined letters fall apart when they are drawn one by one, so these move as whole lines. */
const JOINED = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff]/;
const LETTERS = new Intl.Segmenter(undefined, { granularity: "grapheme" });

export const newText = (change: Partial<TextContent> = {}): TextContent => ({
  type: "text", text: "", font: PLAIN, weight: 700, italic: false, size: 0.09, color: "#ffffff", align: "center", outline: 0, outlineColor: "#000000",
  shadow: 0, boxColor: null, letterSpacing: 0, lineHeight: 1.1, animation: null, ...change,
});

// Animations -------------------------------------------------------------------------------------------

/** How a part of the text differs from how it is at rest. Distances are shares of the letters' size. */
interface Pose {
  alpha: number;
  x: number;
  y: number;
  scale: number;
  turn: number;
  /** Written in the second colour. */
  lit: boolean;
}
interface Motion {
  unit: "letter" | "word" | "all";
  /** It never comes to rest. */
  loops: boolean;
  /** Seconds from one part to the next, and how long each takes. */
  each: number;
  takes: number;
  pose: (share: number, seconds: number, index: number) => Partial<Pose>;
}

const { out, back, bounce, elastic } = EASES;

export const MOTIONS: Record<string, Motion> = {
  typewriter: { unit: "letter", loops: false, each: 0.045, takes: 0, pose: (share) => ({ alpha: share >= 1 ? 1 : 0 }) },
  pop: { unit: "word", loops: false, each: 0.13, takes: 0.26, pose: (share) => ({ alpha: Math.min(1, share * 4), scale: 0.4 + 0.6 * back(share) }) },
  rise: { unit: "letter", loops: false, each: 0.025, takes: 0.38, pose: (share) => ({ alpha: share, y: 0.7 * (1 - out(share)) }) },
  fade: { unit: "word", loops: false, each: 0.16, takes: 0.45, pose: (share) => ({ alpha: share }) },
  drop: { unit: "letter", loops: false, each: 0.04, takes: 0.55, pose: (share) => ({ alpha: Math.min(1, share * 5), y: -1.1 * (1 - bounce(share)) }) },
  slam: { unit: "all", loops: false, each: 0, takes: 0.3, pose: (share) => ({ alpha: Math.min(1, share * 3), scale: 1 + 1.4 * (1 - out(share)) }) },
  swing: { unit: "word", loops: false, each: 0.1, takes: 0.9, pose: (share) => ({ alpha: Math.min(1, share * 6), turn: 0.55 * (1 - elastic(share)) }) },
  karaoke: { unit: "word", loops: false, each: 0.32, takes: 0.32, pose: (share) => ({ lit: share > 0 && share < 1, scale: 1 + 0.1 * Math.sin(Math.PI * share) }) },
  wave: { unit: "letter", loops: true, each: 0, takes: 0, pose: (_, seconds, index) => ({ y: 0.11 * Math.sin(seconds * 5.2 - index * 0.55) }) },
  shake: { unit: "letter", loops: true, each: 0, takes: 0, pose: (_, seconds, index) => {
    const step = Math.floor(seconds * 18);
    const roll = (salt: number) => ((Math.sin((step + 1) * 12.9898 + index * 78.233 + salt) * 43758.5453) % 1);
    return { x: 0.035 * roll(1), y: 0.035 * roll(5), turn: 0.05 * roll(9) };
  } },
  pulse: { unit: "all", loops: true, each: 0, takes: 0, pose: (_, seconds) => ({ scale: 1 + 0.045 * Math.sin(seconds * 6.2) }) },
};
export const MOTION_NAMES = Object.keys(MOTIONS);

const plain = (text: string) => text.replace(/\s+/g, "");
function parts(content: TextContent, unit: Motion["unit"]): number {
  if (unit === "all") return 1;
  if (unit === "word") return content.text.split(/\s+/).filter(Boolean).length;
  return JOINED.test(content.text) ? content.text.split("\n").length : [...LETTERS.segment(plain(content.text))].length;
}

/** Seconds until nothing moves any more: 0 for a still text, infinite for one that never rests. */
export function restsAfter(content: TextContent): number {
  const motion = content.animation ? MOTIONS[content.animation] : undefined;
  if (!motion || !content.text.trim()) return 0;
  if (motion.loops) return Infinity;
  return Math.max(0, parts(content, motion.unit) - 1) * motion.each + motion.takes + 0.02;
}

// Laying out -------------------------------------------------------------------------------------------

interface Piece {
  text: string;
  /** From the start of its line, and its width. */
  x: number;
  width: number;
  letters: { text: string; x: number; width: number }[] | null;
}
interface Line {
  text: string;
  width: number;
  words: Piece[];
}
export interface Layout {
  content: TextContent;
  /** Size of the letters in pixels. */
  size: number;
  lines: Line[];
  /** The whole picture, with the same margin on both sides. */
  width: number;
  height: number;
  block: { width: number; height: number };
  margin: { x: number; y: number };
}

export const fontOf = (content: TextContent, size: number) =>
  `${content.italic ? "italic " : ""}${hasWeights(content.font) ? content.weight : 400} ${size}px "${content.font}", "${PLAIN}", "Segoe UI Emoji", sans-serif`;

const ruler = () => (shared ??= new OffscreenCanvas(1, 1).getContext("2d")!);
let shared: OffscreenCanvasRenderingContext2D | null = null;

/** `density` is how many pixels to draw for each pixel of the canvas. */
export function layout(content: TextContent, canvas: Canvas, density: number): Layout {
  const pen = ruler();
  const size = content.size * canvas.height * density;
  pen.font = fontOf(content, size);
  pen.letterSpacing = `${content.letterSpacing * size}px`;
  const space = content.letterSpacing * size;
  const wide = (text: string) => pen.measureText(text).width;
  const most = WIDEST * canvas.width * density;
  const texts: string[] = [];
  for (const line of content.text.split("\n")) {
    let now = "";
    for (const word of line.split(/(?<=\s)/)) {
      if (now.trim() && wide((now + word).trimEnd()) > most) {
        texts.push(now.trimEnd());
        now = word;
      } else now += word;
    }
    texts.push(now.trimEnd());
  }
  const joined = JOINED.test(content.text);
  const motion = content.animation ? MOTIONS[content.animation] : undefined;
  const lines = texts.map((text): Line => {
    const words: Piece[] = [];
    if (motion && !joined && motion.unit !== "all") {
      // Measured from the start of the line, so that letters keep the distance they have in it.
      for (const { 0: word, index } of text.matchAll(/\S+/g)) {
        const x = wide(text.slice(0, index));
        const letters = motion.unit === "letter"
          ? [...LETTERS.segment(word)].map((one) => ({ text: one.segment, x: wide(text.slice(0, index + one.index)), width: wide(one.segment) }))
          : null;
        words.push({ text: word, x, width: wide(word), letters });
      }
    } else if (text) words.push({ text, x: 0, width: wide(text), letters: null });
    // The last letter has no distance to anything.
    return { text, width: Math.max(0, wide(text) - space), words };
  });
  const block = { width: Math.max(1, ...lines.map((line) => line.width)), height: lines.length * content.lineHeight * size };
  const loose = motion ? size * 0.75 : 0;
  const around = outlineOf(content, size) + (content.shadow ? size * 0.22 : 0) + size * 0.12 + loose;
  const box = content.boxColor ? size * 0.34 : 0;
  const margin = { x: Math.ceil(around + box), y: Math.ceil(around + box * 0.6) };
  return { content, size, lines, block, margin, width: Math.ceil(block.width) + margin.x * 2, height: Math.ceil(block.height) + margin.y * 2 };
}
const outlineOf = (content: TextContent, size: number) => content.outline * size * 0.16;

// Drawing ----------------------------------------------------------------------------------------------

const REST: Pose = { alpha: 1, x: 0, y: 0, scale: 1, turn: 0, lit: false };

/** Draws onto a canvas that is as large as the layout says and empty. */
export function drawText(pen: Pen, made: Layout, seconds: number) {
  const { content, size, lines, block, margin } = made;
  const motion = content.animation ? MOTIONS[content.animation] : undefined;
  const outline = outlineOf(content, size);
  pen.save();
  pen.font = fontOf(content, size);
  pen.letterSpacing = `${content.letterSpacing * size}px`;
  pen.textBaseline = "alphabetic";
  pen.textAlign = "left";
  pen.lineJoin = "round";
  pen.miterLimit = 2;
  const letters = pen.measureText("Hx");
  const [up, down] = [letters.fontBoundingBoxAscent, letters.fontBoundingBoxDescent];
  const step = content.lineHeight * size;
  const start = (line: Line) => margin.x + (content.align === "start" ? 0 : content.align === "end" ? block.width - line.width : (block.width - line.width) / 2);
  const base = (index: number) => margin.y + index * step + (step + up - down) / 2;

  /** Each part in its pose. All parts are drawn once per layer, so that no outline lies over a letter. */
  const each = (paint: (text: string, x: number, y: number, pose: Pose) => void) => {
    let count = 0;
    lines.forEach((line, index) => {
      for (const word of line.words) {
        for (const part of word.letters ?? [word]) {
          const at = motion ? (motion.loops ? 1 : motion.takes ? Math.min(1, Math.max(0, (seconds - count * motion.each) / motion.takes)) : +(seconds >= count * motion.each)) : 1;
          const pose: Pose = motion ? { ...REST, ...motion.pose(at, seconds, count) } : REST;
          if (!motion || motion.unit !== "all") count++;
          if (pose.alpha <= 0) continue;
          const [x, y] = [start(line) + part.x, base(index)];
          if (pose === REST) {
            paint(part.text, x, y, pose);
            continue;
          }
          const [middleX, middleY] = motion!.unit === "all" ? [margin.x + block.width / 2, margin.y + block.height / 2] : [x + part.width / 2, y - up * 0.35];
          pen.save();
          pen.globalAlpha = pose.alpha;
          pen.translate(middleX + pose.x * size, middleY + pose.y * size);
          pen.rotate(pose.turn);
          pen.scale(pose.scale, pose.scale);
          paint(part.text, x - middleX, y - middleY, pose);
          pen.restore();
        }
      }
    });
  };

  if (content.boxColor && lines.some((line) => line.text)) {
    const alpha = motion?.unit === "all" ? (motion.pose(motion.loops ? 1 : Math.min(1, seconds / (motion.takes || 1)), seconds, 0).alpha ?? 1) : motion && !motion.loops ? Math.min(1, seconds / 0.15) : 1;
    pen.save();
    pen.globalAlpha = alpha;
    pen.fillStyle = content.boxColor;
    const [padX, padY] = [size * 0.3, size * 0.14];
    pen.beginPath();
    lines.forEach((line, index) => {
      if (!line.text) return;
      const middle = base(index) - (up - down) / 2;
      const half = Math.max(step / 2 + 0.5, (up + down) * 0.42) + (lines.length === 1 ? padY : padY * 0.5);
      pen.roundRect(start(line) - padX, middle - half, line.width + padX * 2, half * 2, size * 0.16);
    });
    pen.fill();
    pen.restore();
  }
  if (content.shadow) {
    pen.save();
    // Only the shadow: the letters themselves are far off to the side.
    const away = made.width * 2 + 4000;
    pen.shadowColor = `rgb(0 0 0 / ${Math.min(1, 0.35 + content.shadow * 0.65)})`;
    pen.shadowBlur = size * 0.16 * content.shadow;
    pen.shadowOffsetX = away;
    pen.shadowOffsetY = size * 0.075 * content.shadow;
    pen.fillStyle = "#000";
    pen.strokeStyle = "#000";
    pen.lineWidth = outline * 2;
    pen.translate(-away, 0);
    each((text, x, y) => {
      if (outline) pen.strokeText(text, x, y);
      pen.fillText(text, x, y);
    });
    pen.restore();
  }
  if (outline) {
    pen.strokeStyle = content.outlineColor;
    pen.lineWidth = outline * 2;
    each((text, x, y) => pen.strokeText(text, x, y));
  }
  each((text, x, y, pose) => {
    pen.fillStyle = pose.lit ? "#ffd23f" : content.color;
    pen.fillText(text, x, y);
  });
  pen.restore();
}

// For the export ---------------------------------------------------------------------------------------

/** Pictures a second of a text that never rests. More would only take longer. */
const LOOP_RATE = 30;

/** The frames of the clip that need a picture of their own, counted in frames of the canvas. */
export function framesOf(clip: PictureClip, fps: number): number[] {
  if (clip.content.type !== "text") return [];
  const rests = restsAfter(clip.content);
  if (!rests) return [0];
  const step = rests === Infinity ? Math.max(1, Math.round(fps / LOOP_RATE)) : 1;
  const last = Math.ceil(Math.min(clip.length, rests) * fps);
  const frames: number[] = [];
  for (let frame = 0; frame < last; frame += step) frames.push(frame);
  if (rests < clip.length) frames.push(last);
  return frames;
}

// Ready-made -------------------------------------------------------------------------------------------

export interface TextStyle {
  id: string;
  content: Partial<TextContent>;
  /** Where it is put, as shares of the canvas. */
  x?: number;
  y?: number;
}

export const STYLES: TextStyle[] = [
  { id: "title", content: { font: "Archivo Black", size: 0.12, shadow: 0.5, letterSpacing: -0.02 } },
  { id: "meme", content: { font: "Anton", size: 0.13, outline: 0.55, letterSpacing: 0.01, lineHeight: 1.15 }, y: 0.86 },
  { id: "subtitle", content: { font: PLAIN, weight: 700, size: 0.058, boxColor: "#101113" }, y: 0.88 },
  { id: "clutch", content: { font: "Bebas Neue", size: 0.17, color: "#ffc533", shadow: 0.9, letterSpacing: 0.03, animation: "slam" } },
  { id: "comic", content: { font: "Bangers", size: 0.15, color: "#ffe03d", outline: 0.6, outlineColor: "#1a1030", letterSpacing: 0.03, animation: "pop" } },
  { id: "bubble", content: { font: "Titan One", size: 0.12, color: "#ffffff", outline: 0.8, outlineColor: "#e0457b", animation: "drop" } },
  { id: "karaoke", content: { font: "Luckiest Guy", size: 0.1, outline: 0.7, letterSpacing: 0.02, lineHeight: 1.2, animation: "karaoke" }, y: 0.76 },
  { id: "marker", content: { font: "Permanent Marker", size: 0.11, color: "#ffffff", shadow: 0.6, animation: "typewriter" } },
  { id: "arcade", content: { font: "Press Start 2P", size: 0.062, color: "#7dffb0", outline: 0.7, outlineColor: "#0b2a1a", lineHeight: 1.6, animation: "typewriter" } },
  { id: "script", content: { font: "Pacifico", size: 0.12, color: "#fff3df", shadow: 0.7, lineHeight: 1.35, animation: "fade" } },
  { id: "block", content: { font: "Rubik Mono One", size: 0.075, color: "#14110a", boxColor: "#e8a401", lineHeight: 1.35, animation: "rise" } },
  { id: "tag", content: { font: PLAIN, weight: 800, size: 0.05, color: "#101113", boxColor: "#ffffff", letterSpacing: 0.04, align: "start" }, x: 0.2, y: 0.12 },
  { id: "rage", content: { font: "Anton", size: 0.16, color: "#ff3b30", outline: 0.35, outlineColor: "#ffffff", animation: "shake" } },
  { id: "calm", content: { font: PLAIN, weight: 300, size: 0.08, letterSpacing: 0.22, shadow: 0.35, animation: "fade" } },
];
