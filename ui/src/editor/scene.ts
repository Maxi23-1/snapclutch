// What is seen at one moment and where. The same rules as `crates/montage/src/scene.rs`, in words in
// `crates/montage/PREVIEW.md`. `tests/scene.test.ts` checks them against the values of the Rust side.

import type { Animated, Ease, Id, Media, ParamSpec, PictureClip, PictureEffect, PictureTrack, Project, ShaderSpec, Transition } from "../lib/api";

/** Two moments closer than this are the same. Far shorter than a frame. */
export const CLOSE = 1e-4;
/** Most parameters a shader can have. */
export const MOST_PARAMS = 16;

export const EASES: Record<Ease, (t: number) => number> = {
  hold: (t) => (t >= 1 ? 1 : 0),
  linear: (t) => t,
  in: (t) => t ** 3,
  out: (t) => 1 - (1 - t) ** 3,
  inOut: (t) => (t < 0.5 ? 4 * t ** 3 : 1 - 4 * (1 - t) ** 3),
  back: (t) => 1 - 2.7 * (1 - t) ** 3 + 1.7 * (1 - t) ** 2,
  bounce: (t) => {
    const s = 2.75 * t;
    if (s < 1) return s * s;
    if (s < 2) return (s - 1.5) ** 2 + 0.75;
    if (s < 2.5) return (s - 2.25) ** 2 + 0.9375;
    return (s - 2.625) ** 2 + 0.984375;
  },
  elastic: (t) => (t <= 0 ? 0 : t >= 1 ? 1 : 1 + 2 ** (-10 * t) * Math.sin(((10 * t - 0.75) * 2 * Math.PI) / 3)),
};

/** Runs an ease for a share of the way, which may lie outside of it. */
export const eased = (ease: Ease, t: number) => EASES[ease](Math.min(1, Math.max(0, t)));

/** The value of something that can move, `at` seconds after the start of its clip. */
export function valueAt(animated: Animated, at: number, mix: (a: number, b: number, t: number) => number = straight): number {
  const { keys } = animated;
  if (!keys.length) return animated.value;
  // The first key that is still to come.
  let next = 0;
  while (next < keys.length && keys[next].at <= at) next++;
  if (next === 0) return keys[0].value;
  if (next === keys.length) return keys[next - 1].value;
  const [a, b] = [keys[next - 1], keys[next]];
  return mix(a.value, b.value, eased(a.ease, (at - a.at) / (b.at - a.at)));
}
const straight = (a: number, b: number, t: number) => a + (b - a) * t;

/** Red, green and blue each on their own. */
function mixColors(a: number, b: number, t: number): number {
  let mixed = 0;
  for (const shift of [16, 8, 0]) {
    const [from, to] = [(a >> shift) & 255, (b >> shift) & 255];
    mixed |= Math.min(255, Math.max(0, Math.round(from + (to - from) * t))) << shift;
  }
  return mixed;
}
export const colorAt = (animated: Animated, at: number) => valueAt(animated, at, mixColors);

export const still = (value: number): Animated => ({ value, keys: [] });

export const endOf = (clip: { start: number; length: number }) => clip.start + clip.length;

/** Where the last clip ends. Adjust clips alone do not make a project longer. */
export function lengthOf(project: Pick<Project, "pictures" | "sounds">): number {
  let last = 0;
  for (const track of project.pictures) for (const clip of track.clips) if (clip.content.type !== "adjust") last = Math.max(last, endOf(clip));
  for (const track of project.sounds) for (const clip of track.clips) last = Math.max(last, endOf(clip));
  return last;
}

export interface Seen {
  clip: PictureClip;
  /** Seconds after the start of the clip. During a transition it can be beyond the end. */
  at: number;
}
export interface Change {
  by: Transition;
  /** Eased, so it can leave 0 to 1 for a moment. */
  progress: number;
  since: number;
  length: number;
  leaves: boolean;
  before: Seen | null;
}
export interface Shown extends Seen {
  track: Id;
  transition: Change | null;
}

/** Transitions never overlap within a clip. The first one comes first. */
export function transitionLengths(clip: PictureClip): [enter: number, leave: number] {
  const enter = Math.min(clip.enter?.length ?? 0, clip.length);
  return [enter, Math.min(clip.leave?.length ?? 0, clip.length - enter)];
}

/** The place of the clip among the first `count` that began last and is still there, or -1. */
function current(clips: PictureClip[], count: number, at: number): number {
  let [low, high] = [0, count];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (clips[middle].start <= at + CLOSE) low = middle + 1;
    else high = middle;
  }
  for (let index = low - 1; index >= 0; index--) if (endOf(clips[index]) > at + CLOSE) return index;
  return -1;
}

/** The clips have to be in the order of their start. */
export function shownOn(track: PictureTrack, at: number): Shown | null {
  const { clips } = track;
  const index = current(clips, clips.length, at);
  if (index < 0) return null;
  const clip = clips[index];
  const local = at - clip.start;
  const shown: Shown = { clip, at: Math.max(0, local), track: track.id, transition: null };
  const [enter, leave] = transitionLengths(clip);
  if (clip.enter && local < enter - CLOSE) {
    // What was seen right before goes on, even if it was cut there.
    const before = current(clips, index, clip.start - 2 * CLOSE);
    shown.transition = {
      by: clip.enter,
      progress: eased(clip.enter.ease, local / enter),
      since: Math.max(0, local),
      length: enter,
      leaves: false,
      before: before < 0 ? null : { clip: clips[before], at: at - clips[before].start },
    };
    return shown;
  }
  const since = local - (clip.length - leave);
  if (clip.leave && leave > 0 && since > -CLOSE && !isFollowed(clips, index)) {
    shown.transition = { by: clip.leave, progress: eased(clip.leave.ease, since / leave), since: Math.max(0, since), length: leave, leaves: true, before: null };
  }
  return shown;
}

/** Whether another clip comes in with a transition at the end of this one, and so takes its place. */
function isFollowed(clips: PictureClip[], index: number): boolean {
  const end = endOf(clips[index]);
  for (let next = index + 1; next < clips.length && clips[next].start <= end + CLOSE; next++) if (clips[next].enter) return true;
  return false;
}

/** From the bottom to the top. */
export function shownAt(project: Pick<Project, "pictures">, at: number): Shown[] {
  const all: Shown[] = [];
  for (const track of project.pictures) {
    const shown = track.hidden ? null : shownOn(track, at);
    if (shown) all.push(shown);
  }
  return all;
}

type Timed = Pick<PictureClip, "from" | "length" | "speed" | "reverse"> & { freeze?: boolean };

/** Seconds in the source that are shown `at` seconds after the start of the clip. */
export function sourceTime(clip: Timed, at: number, duration: number): number {
  const time = clip.freeze ? clip.from : clip.reverse ? clip.from + (clip.length - at) * clip.speed : clip.from + at * clip.speed;
  return Math.min(duration > 0 ? duration : Infinity, Math.max(0, time));
}

/** The same as the number of a picture in a source with this frame rate. */
export function sourceFrame(clip: Timed, at: number, duration: number, fps: number): number {
  const frame = sourceTime(clip, at, duration) * fps;
  const last = duration > 0 ? Math.max(0, Math.floor(duration * fps - CLOSE * fps)) : Infinity;
  const whole = clip.reverse && !clip.freeze ? Math.ceil(frame - CLOSE * fps) - 1 : Math.floor(frame + CLOSE * fps);
  return Math.min(last, Math.max(0, whole));
}

export interface Place {
  /** The middle, and the size, as shares of the canvas. */
  x: number;
  y: number;
  width: number;
  height: number;
  /** Radians, clockwise. */
  turn: number;
}
export const WHOLE: Place = { x: 0.5, y: 0.5, width: 1, height: 1, turn: 0 };

/** How large a picture is before it is placed: in pixels of the source, or as shares of the canvas for text. */
export type Natural = { pixels: [number, number] } | { share: [number, number] };

const THIN = 0.005;
const snapped = (size: number) => (Math.abs(size - 1) < THIN ? 1 : size);

/** Size at a scale of 1, as shares of the canvas. */
export function sizeOf(clip: Pick<PictureClip, "crop" | "fit">, natural: Natural, canvas: { width: number; height: number }): [number, number] {
  const [left, top, right, bottom] = clip.crop;
  const [across, down] = [1 - left - right, 1 - top - bottom];
  if ("share" in natural) return [natural.share[0] * across, natural.share[1] * down];
  const [width, height] = [(natural.pixels[0] * across) / canvas.width, (natural.pixels[1] * down) / canvas.height];
  if (width <= 0 || height <= 0 || clip.fit === "stretch") return [1, 1];
  const by = clip.fit === "contain" ? Math.min(1 / width, 1 / height) : Math.max(1 / width, 1 / height);
  return [snapped(width * by), snapped(height * by)];
}

export function placeOf(clip: PictureClip, at: number, natural: Natural, canvas: { width: number; height: number }): Place {
  const [width, height] = sizeOf(clip, natural, canvas);
  const scale = valueAt(clip.scale, at);
  return { x: valueAt(clip.x, at), y: valueAt(clip.y, at), width: width * scale, height: height * scale, turn: (valueAt(clip.rotation, at) * Math.PI) / 180 };
}

/** An adjust clip that is not placed in any way is the canvas itself. */
export const isWhole = (clip: PictureClip, place: Place) =>
  place.x === 0.5 && place.y === 0.5 && place.width === 1 && place.height === 1 && place.turn === 0 && clip.crop.every((side) => side === 0) && !clip.flipX && !clip.flipY && clip.corners === 0;

/** The value that a shader gets: in range, whole for choices, and the default if it is no number. */
export function tidyValue(param: ParamSpec, value: number | undefined): number {
  if (value === undefined || !Number.isFinite(value)) return param.default;
  const limited = Math.min(param.max, Math.max(param.min, value));
  return param.choices.length ? Math.round(limited) : limited;
}

export const effectValue = (effect: PictureEffect, param: ParamSpec, at: number) => {
  const animated = effect.params[param.id];
  return tidyValue(param, animated && (param.unit === "color" ? colorAt(animated, at) : valueAt(animated, at)));
};

export function effectValues(effect: PictureEffect, spec: ShaderSpec, at: number, into: Float32Array, offset: number) {
  spec.params.slice(0, MOST_PARAMS).forEach((param, index) => (into[offset + index] = effectValue(effect, param, at)));
}

export function transitionValues(by: Transition, spec: ShaderSpec, into: Float32Array, offset: number) {
  spec.params.slice(0, MOST_PARAMS).forEach((param, index) => (into[offset + index] = tidyValue(param, by.params[param.id])));
}

export const mediaOf = (clip: PictureClip, media: Map<Id, Media>): Media | null => (clip.content.type === "media" ? (media.get(clip.content.media) ?? null) : null);
