// Paints the timeline. Pictures and waveforms are too many shapes for the page itself, so they go on a
// canvas.

import type { Media, PictureClip, SoundClip } from "../lib/api";
import { rulerStep } from "../lib/ruler";
import { envelope, keyTimes, lineAt, sourceAt, type AnyClip } from "./edit";
import { COLOURS, colourName } from "./palette";
import { transitionLengths } from "./scene";
import { strips } from "./strips.svelte";
import { BAR, beatOf, gridStep, type Tempo } from "./tempo";
import { tiles } from "./tiles";
import { waves } from "./waves.svelte";

export const RULER = 28;
/** The volume line shows levels up to this. */
export const TOP_LEVEL = 2;
const PAD = 5;

export interface Theme {
  light: boolean;
  stage: string;
  card: string;
  raised: string;
  hover: string;
  text: string;
  dim: string;
  faint: string;
  line: string;
  accent: string;
  corner: number;
  /** Of the kinds of things, by their names. */
  kinds: Record<string, string>;
}

export function readTheme(): Theme {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string) => style.getPropertyValue(name).trim();
  return {
    light: document.documentElement.dataset.theme === "light",
    stage: read("--stage"), card: read("--card"), raised: read("--raised"), hover: read("--hover"), text: read("--text"), dim: read("--dim"), faint: read("--faint"), line: read("--line"),
    accent: read("--accent-line"), corner: Number(read("--round")) * 9,
    kinds: Object.fromEntries([...COLOURS, "--title", "--layer"].map((name) => [name, read(name)])),
  };
}

const FONT = '"Inter Variable", "Segoe UI", system-ui, sans-serif';

/** Sizes the canvas for sharp lines and returns a context that counts in CSS pixels. */
export function prepare(canvas: HTMLCanvasElement, width: number, height: number): CanvasRenderingContext2D {
  const ratio = devicePixelRatio || 1;
  const [w, h] = [Math.max(1, Math.round(width * ratio)), Math.max(1, Math.round(height * ratio))];
  if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
  const pen = canvas.getContext("2d")!;
  pen.setTransform(ratio, 0, 0, ratio, 0, 0);
  pen.clearRect(0, 0, width, height);
  return pen;
}

// Colours ----------------------------------------------------------------------------------------------

const channels = (color: string) => [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
const mixed = (a: string, b: string, share: number) => {
  const [from, to] = [channels(a), channels(b)];
  return `#${from.map((value, at) => Math.round(value + (to[at] - value) * share).toString(16).padStart(2, "0")).join("")}`;
};

interface Tone {
  fill: string;
  strong: string;
  /** For the waveform, as 0xBBGGRR. */
  ink: number;
}
const tones = new Map<string, Tone>();
/** What a colour comes to on this background: a quiet surface, and something to draw on it with. */
function toneOf(color: string, theme: Theme): Tone {
  const key = color + theme.stage;
  let tone = tones.get(key);
  if (!tone) {
    const strong = theme.light ? mixed(color, "#0a1016", 0.42) : mixed(color, "#ffffff", 0.12);
    const [r, g, b] = channels(strong);
    tone = { fill: mixed(theme.stage, color, theme.light ? 0.42 : 0.3), strong, ink: (b << 16) | (g << 8) | r };
    tones.set(key, tone);
  }
  return tone;
}

// Time -------------------------------------------------------------------------------------------------

export function clockLabel(seconds: number, step: number): string {
  const digits = step >= 1 ? 0 : step >= 0.1 ? 1 : 2;
  const units = Math.round(seconds * 10 ** digits);
  const second = 10 ** digits;
  const minutes = Math.floor(units / (60 * second));
  return `${minutes}:${((units - minutes * 60 * second) / second).toFixed(digits).padStart(digits ? 3 + digits : 2, "0")}`;
}

export function drawRuler(pen: CanvasRenderingContext2D, theme: Theme, from: number, scale: number, width: number, end: number) {
  const step = rulerStep(scale, 84);
  const parts = step * scale > 170 ? 10 : 5;
  const minor = step / parts;
  pen.font = `560 11.5px ${FONT}`;
  pen.textBaseline = "middle";
  pen.textAlign = "left";
  for (let at = Math.floor(from / minor); at * minor * scale <= from * scale + width; at++) {
    if (at < 0) continue;
    const x = Math.round((at * minor - from) * scale);
    const major = at % parts === 0;
    pen.fillStyle = theme.faint;
    // Behind the end there is nothing yet.
    pen.globalAlpha = (major ? 0.8 : 0.35) * (at * minor > end + 0.001 ? 0.5 : 1);
    pen.fillRect(x, major ? RULER - 10 : RULER - 6, 1, major ? 7 : 3);
    if (major) {
      pen.globalAlpha = at * minor > end + 0.001 ? 0.55 : 1;
      pen.fillStyle = theme.dim;
      pen.fillText(clockLabel(at * minor, step), x + 5, 9);
    }
  }
  pen.globalAlpha = 1;
}

/** Beats, and stronger the bars, over all tracks. */
export function drawBeats(pen: CanvasRenderingContext2D, theme: Theme, tempo: Tempo, from: number, scale: number, width: number, height: number) {
  const step = gridStep(tempo, scale);
  const length = beatOf(tempo) * step;
  pen.fillStyle = theme.text;
  for (let line = Math.max(0, Math.ceil((from - tempo.start) / length)); ; line++) {
    const x = Math.round((tempo.start + line * length - from) * scale);
    if (x > width) break;
    const beat = line * step;
    const isStrong = step >= BAR ? beat % (BAR * 4 * Math.max(1, step / BAR)) === 0 : beat % BAR === 0;
    pen.globalAlpha = isStrong ? 0.26 : 0.09;
    pen.fillRect(x, RULER, 1, height);
  }
  pen.globalAlpha = 1;
}

// Clips ------------------------------------------------------------------------------------------------

export interface Look {
  color: number;
  selected: boolean;
  /** The one that was pointed at, and not only linked to it. */
  main: boolean;
  /** Under the pointer, so its handles show. */
  hovered: boolean;
  /** Nobody sees or hears it. */
  silent: boolean;
  /** Being moved. */
  lifted: boolean;
  lines: boolean;
  /** The transition that is selected on it. */
  joint: "enter" | "leave" | null;
  /** Moments of beats in the recording. */
  beats: number[] | null;
}
export interface Window {
  from: number;
  scale: number;
  width: number;
}

export const levelToY = (level: number, y: number, height: number) => y + PAD + (1 - Math.min(TOP_LEVEL, level) / TOP_LEVEL) * (height - PAD * 2);
export const levelFromY = (y: number, height: number) => {
  const level = (1 - (y - PAD) / (height - PAD * 2)) * TOP_LEVEL;
  return Math.abs(level - 1) < 0.05 ? 1 : Math.min(TOP_LEVEL, Math.max(0, level));
};

export function drawClip(pen: CanvasRenderingContext2D, theme: Theme, clip: AnyClip, media: Media | undefined, name: string, look: Look, view: Window, y: number, height: number) {
  const { from, scale, width } = view;
  const left = (clip.start - from) * scale;
  const right = left + clip.length * scale;
  if (right < -4 || left > width + 4) return;
  // Far past the edges nothing is seen, and long shapes lose precision.
  const [x0, x1] = [Math.max(left, -30), Math.min(right, width + 30)];
  const w = Math.max(2, x1 - x0 - 1);
  const corner = Math.min(theme.corner, w / 2, height / 3);
  const isPicture = "content" in clip;
  const kind = isPicture ? clip.content.type : "sound";
  const tone = toneOf(isPicture ? (clip.content.type === "text" ? theme.kinds["--title"] : clip.content.type === "solid" ? clip.content.color : theme.kinds["--layer"]) : theme.kinds[colourName(look.color)], theme);

  pen.save();
  pen.globalAlpha = look.silent ? 0.35 : 1;
  pen.beginPath();
  pen.roundRect(x0, y, w, height, corner);
  if (look.lifted) {
    pen.shadowColor = "rgb(0 0 0 / 0.5)";
    pen.shadowBlur = 20;
    pen.shadowOffsetY = 6;
  }
  pen.fillStyle = kind === "media" ? theme.raised : tone.fill;
  pen.fill();
  pen.shadowColor = "transparent";
  pen.clip();

  if (isPicture) {
    if (clip.content.type === "media" && media) drawStrip(pen, clip, media, left, Math.max(0, x0), Math.min(width, x0 + w), scale, y, height);
    else if (clip.content.type === "solid") {
      pen.fillStyle = clip.content.color;
      pen.fillRect(x0, y + height - 4, w, 4);
    } else if (clip.content.type === "adjust") {
      pen.strokeStyle = tone.strong;
      pen.globalAlpha *= 0.28;
      pen.beginPath();
      for (let x = Math.floor(x0 / 9) * 9 - height; x < x0 + w; x += 9) {
        pen.moveTo(x, y + height);
        pen.lineTo(x + height, y);
      }
      pen.stroke();
      pen.globalAlpha = look.silent ? 0.35 : 1;
    }
  } else {
    drawWave(pen, clip, tone.ink, left, Math.max(0, x0), Math.min(width, x0 + w), scale, y, height);
    drawFades(pen, theme, clip, left, x0, x1, scale, y, height);
    if (look.beats) drawPulse(pen, theme, clip, look.beats, left, x0, x1, scale, y, height);
  }

  // What it is, at the part of the clip that is on screen.
  const marks = [clip.speed !== 1 ? `${+clip.speed.toFixed(2)}×` : "", clip.reverse ? "◂◂" : "", isPicture && clip.freeze ? "❚❚" : "", clip.effects.some((effect) => effect.enabled) || (!isPicture && clip.pitch) ? "FX" : ""].filter(Boolean);
  const hasDots = !isPicture && (look.hovered || look.selected) && !look.lines && right - left > 60;
  const [start, end] = [Math.max(left, 0) + (hasDots ? 24 : 8), Math.min(x1, width) - 6];
  let room = end - start;
  if (marks.length && room > 22) {
    pen.font = `650 10px ${FONT}`;
    pen.textBaseline = "middle";
    pen.textAlign = "right";
    const text = marks.join(" ");
    const wide = pen.measureText(text).width;
    if (wide + 12 < room) {
      pen.fillStyle = "rgb(10 11 12 / 0.72)";
      pen.beginPath();
      pen.roundRect(end - wide - 9, y + 5, wide + 9, 16, 4);
      pen.fill();
      pen.fillStyle = "#fff";
      pen.fillText(text, end - 4.5, y + 13.5);
      room -= wide + 16;
    }
  }
  if (kind !== "media" && room > 24) {
    pen.font = `580 11.5px ${FONT}`;
    pen.textBaseline = "middle";
    pen.textAlign = "left";
    // The name of a sound lies over its wave, so it gets a ground of its own.
    const text = shorten(pen, name, room);
    if (text) {
      const middle = isPicture ? y + height / 2 + 0.5 : y + 12;
      if (!isPicture) {
        pen.globalAlpha *= 0.82;
        pen.fillStyle = tone.fill;
        pen.beginPath();
        pen.roundRect(start - 4, y + 4, pen.measureText(text).width + 8, 16, 4);
        pen.fill();
        pen.globalAlpha = look.silent ? 0.35 : 1;
      }
      pen.fillStyle = theme.text;
      pen.fillText(text, start, middle);
    }
  }
  if (isPicture) drawJoints(pen, theme, clip, look, left, right, scale, y, height);
  if (!isPicture && look.lines) drawLine(pen, theme, clip, left, x0, x1, scale, y, height);
  pen.restore();

  if (look.selected) {
    pen.strokeStyle = theme.accent;
    pen.globalAlpha = look.main ? 1 : 0.62;
    pen.lineWidth = look.main ? 2 : 1.5;
    pen.beginPath();
    pen.roundRect(x0 + 1, y + 1, w - 2, height - 2, Math.max(1, corner - 1));
    pen.stroke();
    pen.globalAlpha = 1;
  }
  if ((look.hovered || look.selected) && right - left > 26) {
    // Where it can be taken to make it longer or shorter.
    pen.fillStyle = look.selected ? theme.accent : "#fff";
    pen.globalAlpha = look.hovered ? 1 : 0.9;
    for (const x of [left + 3, right - 7]) {
      if (x < -8 || x > width + 8) continue;
      pen.beginPath();
      pen.roundRect(x, y + height / 2 - 9, 3, 18, 1.5);
      pen.fill();
    }
    pen.globalAlpha = 1;
  }
  if (hasDots && !isPicture) {
    for (const x of [left + clip.fadeIn * scale, right - clip.fadeOut * scale]) dot(pen, Math.min(Math.max(x, left + 14), right - 15), y + 8, 4);
  }
  if (isPicture && look.selected) {
    for (const at of keyTimes(clip)) {
      const x = left + at * scale;
      if (x < -8 || x > width + 8) continue;
      pen.save();
      pen.translate(x, y + height - 9);
      pen.rotate(Math.PI / 4);
      pen.fillStyle = "#fff";
      pen.strokeStyle = "rgb(10 11 12 / 0.8)";
      pen.lineWidth = 1.5;
      pen.beginPath();
      pen.rect(-3.5, -3.5, 7, 7);
      pen.fill();
      pen.stroke();
      pen.restore();
    }
  }
}

function dot(pen: CanvasRenderingContext2D, x: number, y: number, radius: number) {
  pen.beginPath();
  pen.arc(x, y, radius, 0, 7);
  pen.fillStyle = "#fff";
  pen.fill();
  pen.strokeStyle = "rgb(10 11 12 / 0.8)";
  pen.lineWidth = 1.5;
  pen.stroke();
}

/** Small pictures next to each other, each from the moment that is at its middle. */
function drawStrip(pen: CanvasRenderingContext2D, clip: PictureClip, media: Media, left: number, x0: number, x1: number, scale: number, y: number, height: number) {
  if (x1 <= x0) return;
  const wide = (height * (media.width || 16)) / (media.height || 9);
  // Very tall or flat pictures would become too many or too few.
  const cell = Math.min(height * 2.4, Math.max(height * 0.5, wide));
  const row = strips.of(media, (cell / scale) * clip.speed);
  if (!row) return;
  const each = row.picture.width / row.count;
  const tall = row.picture.height;
  // Cuts off what does not fit instead of squeezing it.
  const part = Math.min(1, cell / wide);
  for (let index = Math.floor((x0 - left) / cell); left + index * cell < x1; index++) {
    const x = left + index * cell;
    const at = Math.min(clip.length, Math.max(0, ((index + 0.5) * cell) / scale));
    const share = media.duration ? sourceAt(clip, at) / media.duration : 0;
    const which = Math.min(row.count - 1, Math.max(0, Math.floor(share * row.count)));
    pen.drawImage(row.picture, which * each + (each * (1 - part)) / 2, 0, each * part, tall, x, y, cell + 0.5, height);
  }
}

/** Transitions: a slanted line through the time that they take. */
function drawJoints(pen: CanvasRenderingContext2D, theme: Theme, clip: PictureClip, look: Look, left: number, right: number, scale: number, y: number, height: number) {
  const [enter, leave] = transitionLengths(clip);
  for (const [length, side] of [[enter, "enter"], [leave, "leave"]] as const) {
    if (!length || !clip[side]) continue;
    const w = Math.max(6, length * scale);
    const x = side === "enter" ? left : right - w - 1;
    pen.fillStyle = "rgb(10 11 12 / 0.55)";
    pen.fillRect(x, y, w, height);
    pen.strokeStyle = look.joint === side ? theme.accent : "#fff";
    pen.lineWidth = look.joint === side ? 2.5 : 1.5;
    pen.globalAlpha = 0.95;
    pen.beginPath();
    pen.moveTo(x + 1, side === "enter" ? y + height - 1 : y + 1);
    pen.lineTo(x + w - 1, side === "enter" ? y + 1 : y + height - 1);
    pen.stroke();
    if (look.joint === side) pen.strokeRect(x + 1.25, y + 1.25, w - 2.5, height - 2.5);
    pen.globalAlpha = look.silent ? 0.35 : 1;
  }
}

/** Widths of the beginnings of every name, because measuring them in each frame takes long. */
const widths = new Map<string, number[]>();

function shorten(pen: CanvasRenderingContext2D, text: string, room: number): string {
  let known = widths.get(text);
  if (!known) {
    known = Array.from({ length: Math.min(text.length, 200) + 1 }, (_, count) => pen.measureText(text.slice(0, count)).width);
    if (widths.size > 2000) widths.clear();
    widths.set(text, known);
  }
  if (known.at(-1)! <= room) return text;
  const count = known.findLastIndex((width) => width + 10 <= room);
  return count > 0 ? `${text.slice(0, count).trimEnd()}…` : "";
}
/** After the font has arrived. */
export const forgetWidths = () => widths.clear();

/** Stretches of a clip with the level of each: long where nothing changes, a few pixels in a fade. */
function* levels(clip: SoundClip, from: number, to: number, step: number): Generator<[from: number, to: number, level: number]> {
  if (!clip.points.length && !clip.fadeIn && !clip.fadeOut) return yield [from, to, clip.gain];
  let [start, level] = [from, -1];
  for (let at = from; at < to; at += step) {
    const next = clip.gain * envelope(clip, Math.min(at + step / 2, to));
    if (Math.abs(next - level) < 0.004) continue;
    if (at > start) yield [start, at, level];
    [start, level] = [at, next];
  }
  yield [start, to, level];
}

/** How far the wave reaches, and in it the average, which shows where it is loud. */
function drawWave(pen: CanvasRenderingContext2D, clip: SoundClip, ink: number, left: number, x0: number, x1: number, scale: number, y: number, height: number) {
  if (x1 <= x0) return;
  const ratio = pen.getTransform().a;
  const real = (x: number) => Math.round(x * ratio);
  const end = Math.min((x1 - left) / scale, clip.length);
  const color = `rgb(${ink & 255} ${(ink >> 8) & 255} ${ink >> 16}`;
  pen.save();
  pen.resetTransform();
  for (const [from, to, level] of levels(clip, Math.max(0, (x0 - left) / scale), end, 3 / scale)) {
    // Next to nothing would be thinner than a pixel.
    if (level < 0.6) {
      pen.fillStyle = `${color} / 0.4)`;
      pen.fillRect(real(left + from * scale), real(y + 4) + Math.round(real(height - 8) / 2), real(left + to * scale) - real(left + from * scale), 1);
    }
    if (level > 0) tiles.draw(pen, clip.media, sourceAt(clip, from), clip.reverse, (scale * ratio) / clip.speed, real(left + from * scale), real(left + to * scale), real(y + 4), real(height - 8), level, ink);
  }
  pen.restore();
  // What is still being decoded.
  const [first, last] = [clip.from, clip.from + clip.length * clip.speed];
  const known = Math.max(first, waves.known(clip.media));
  if (known > last - 0.1) return;
  const part = ((known - first) / clip.speed) * scale;
  const [a, b] = clip.reverse ? [x0, left + clip.length * scale - part] : [left + part, x1];
  pen.fillStyle = `${color} / 0.3)`;
  pen.fillRect(Math.max(a, x0), y + height / 2 - 1, Math.min(b, x1) - Math.max(a, x0), 2);
}

function drawFades(pen: CanvasRenderingContext2D, theme: Theme, clip: SoundClip, left: number, x0: number, x1: number, scale: number, y: number, height: number) {
  if (!clip.fadeIn && !clip.fadeOut) return;
  const flat = { ...clip, points: [] };
  for (const [start, end] of [[0, clip.fadeIn], [clip.length - clip.fadeOut, clip.length]]) {
    if (end <= start) continue;
    const [a, b] = [Math.max(x0, left + start * scale), Math.min(x1, left + end * scale)];
    if (b <= a) continue;
    pen.beginPath();
    for (let x = a; ; x = Math.min(b, x + 2)) {
      const top = y + (1 - envelope(flat, (x - left) / scale)) * height;
      x === a ? pen.moveTo(x, top) : pen.lineTo(x, top);
      if (x >= b) break;
    }
    pen.strokeStyle = theme.text;
    pen.globalAlpha *= 0.7;
    pen.lineWidth = 1.25;
    pen.stroke();
    pen.globalAlpha /= 0.7;
    pen.lineTo(b, y);
    pen.lineTo(a, y);
    pen.fillStyle = theme.light ? "rgb(255 255 255 / 0.5)" : "rgb(0 0 0 / 0.38)";
    pen.fill();
  }
}

function drawPulse(pen: CanvasRenderingContext2D, theme: Theme, clip: SoundClip, beats: number[], left: number, x0: number, x1: number, scale: number, y: number, height: number) {
  const across = scale / clip.speed;
  // Too close together they say nothing.
  const gap = beats.length > 1 ? (beats[1] - beats[0]) * across : 0;
  const every = gap > 7 ? 1 : gap * 4 > 7 ? 4 : 0;
  if (!every) return;
  pen.fillStyle = theme.text;
  for (let index = 0; index < beats.length; index += every) {
    const inside = clip.reverse ? clip.from + clip.length * clip.speed - beats[index] : beats[index] - clip.from;
    const x = left + inside * across;
    if (inside < 0 || x < x0 || x > x1) continue;
    pen.fillRect(Math.round(x) - 1, y + height - (index % 4 ? 5 : 9), 2, index % 4 ? 5 : 9);
  }
}

function drawLine(pen: CanvasRenderingContext2D, theme: Theme, clip: SoundClip, left: number, x0: number, x1: number, scale: number, y: number, height: number) {
  const at = (seconds: number) => levelToY(lineAt(clip.points, seconds), y, height);
  pen.beginPath();
  pen.moveTo(x0, at((x0 - left) / scale));
  for (const [seconds, level] of clip.points) {
    const x = left + seconds * scale;
    if (x > x0 && x < x1) pen.lineTo(x, levelToY(level, y, height));
  }
  pen.lineTo(x1, at((x1 - left) / scale));
  pen.lineWidth = 4;
  pen.strokeStyle = theme.light ? "rgb(255 255 255 / 0.75)" : "rgb(10 11 12 / 0.6)";
  pen.stroke();
  pen.lineWidth = 1.8;
  pen.strokeStyle = theme.text;
  pen.stroke();
  for (const [seconds, level] of clip.points) dot(pen, left + seconds * scale, levelToY(level, y, height), 4.5);
}

/** The whole project in one narrow strip. */
export function drawOverview(pen: CanvasRenderingContext2D, theme: Theme, rows: { clips: AnyClip[]; color: string }[], length: number, width: number, height: number) {
  const scale = width / length;
  const row = height / Math.max(1, rows.length);
  rows.forEach(({ clips, color }, index) => {
    pen.fillStyle = toneOf(theme.kinds[color], theme).strong;
    pen.globalAlpha = 0.75;
    for (const clip of clips) pen.fillRect(clip.start * scale, index * row + 0.5, Math.max(1, clip.length * scale - 1), Math.max(1, row - 1));
  });
  pen.globalAlpha = 1;
}
