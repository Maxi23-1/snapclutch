// What can be done to clips. Nothing here changes what it is given: every function returns new objects
// and keeps the untouched ones, so that a step of undo costs next to nothing.

import type { Animated, Content, Id, Key, PictureClip, PictureTrack, Project, SoundClip, SoundTrack } from "../lib/api";
import { endOf, still, valueAt } from "./scene";

export { endOf, lengthOf } from "./scene";

export type AnyClip = PictureClip | SoundClip;
export type AnyTrack = PictureTrack | SoundTrack;
export type Side = "pictures" | "sounds";

/** Shortest clip, in seconds. */
export const LEAST = 0.01;
/** Closer than this is the same moment. */
const CLOSE = 0.00005;
export const [SLOWEST, FASTEST] = [0.1, 10];
/** How long something is shown that has no length of its own. */
export const STILL_LENGTH = 5;

/** Moments fall on whole samples, so that the halves of a cut meet exactly. */
export const whole = (seconds: number) => Math.round(seconds * 48000) / 48000;
export const newId = (): Id => crypto.randomUUID().replaceAll("-", "").slice(0, 16);
export const isPicture = (clip: AnyClip): clip is PictureClip => "content" in clip;
export const isMedia = (clip: PictureClip) => clip.content.type === "media";
/** Only what plays from a source has an end. Texts, colours and stills can be as long as anybody wants. */
export const isEndless = (clip: AnyClip) => isPicture(clip) && (!isMedia(clip) || clip.freeze);

export function newPicture(content: Content, name: string, start: number, length: number, link: Id | null = null): PictureClip {
  return {
    id: newId(), link, name, content, start: whole(start), length: whole(length), from: 0, speed: 1, reverse: false, freeze: false,
    crop: [0, 0, 0, 0], fit: "contain", x: still(0.5), y: still(0.5), scale: still(1), rotation: still(0), opacity: still(1),
    flipX: false, flipY: false, corners: 0, blend: "normal", effects: [], enter: null, leave: null,
  };
}

export function newSound(media: string, name: string, start: number, length: number, link: Id | null = null): SoundClip {
  return {
    id: newId(), link, name, media, start: whole(start), length: whole(length), from: 0,
    speed: 1, pitch: 0, reverse: false, gain: 1, fadeIn: 0, fadeOut: 0, points: [], effects: [],
  };
}

export const newPictureTrack = (clips: PictureClip[] = [], name = ""): PictureTrack => ({ id: newId(), name, hidden: false, locked: false, clips });
export const newSoundTrack = (color: number, clips: SoundClip[] = [], name = ""): SoundTrack => ({ id: newId(), name, color, volume: 1, pan: 0, muted: false, solo: false, effects: [], clips });

// Reading ----------------------------------------------------------------------------------------------

/** The volume line, `at` seconds after the start of the clip. */
export function lineAt(points: SoundClip["points"], at: number): number {
  if (!points.length) return 1;
  const next = points.findIndex((point) => point[0] > at);
  if (next === 0) return points[0][1];
  if (next < 0) return points[points.length - 1][1];
  const [[t0, a], [t1, b]] = [points[next - 1], points[next]];
  return a + ((b - a) * (at - t0)) / (t1 - t0);
}

const smooth = (t: number) => t * t * (3 - 2 * t);

/** Level at a moment, with the fades. The Rust side computes the same. */
export function envelope(clip: SoundClip, at: number): number {
  let level = lineAt(clip.points, at);
  if (at < clip.fadeIn) level *= smooth(Math.max(0, at / clip.fadeIn));
  const left = clip.length - at;
  if (left < clip.fadeOut) level *= smooth(Math.max(0, left / clip.fadeOut));
  return level;
}

/** The moment in the recording that is heard or seen `at` seconds after the start of the clip. */
export const sourceAt = (clip: AnyClip, at: number) => (isPicture(clip) && clip.freeze ? clip.from : clip.from + (clip.reverse ? clip.length - at : at) * clip.speed);
/** The stretch of the recording that a clip shows. */
export const stretchOf = (clip: AnyClip): [number, number] => [clip.from, clip.from + clip.length * clip.speed];

export const within = (clip: AnyClip, from: number, to: number) => clip.start >= from - CLOSE && endOf(clip) <= to + CLOSE;
export const overlaps = (clip: AnyClip, from: number, to: number) => clip.start < to - CLOSE && endOf(clip) > from + CLOSE;
export const isFree = (clips: AnyClip[], from: number, to: number) => !clips.some((clip) => overlaps(clip, from, to));

export const tracksOf = (project: Project): AnyTrack[] => [...project.pictures, ...project.sounds];
export const clipsOf = (project: Project): AnyClip[] => tracksOf(project).flatMap((track): AnyClip[] => track.clips);
export const isLocked = (track: AnyTrack) => "locked" in track && track.locked;

/** The clips with everything that is linked to them. */
export function withLinked(project: Project, ids: Iterable<Id>): Set<Id> {
  const all = new Set(ids);
  const links = new Set<Id>();
  const clips = clipsOf(project);
  for (const clip of clips) if (clip.link && all.has(clip.id)) links.add(clip.link);
  if (links.size) for (const clip of clips) if (clip.link && links.has(clip.link)) all.add(clip.id);
  return all;
}

// One clip ---------------------------------------------------------------------------------------------

/** The part of a movement between two moments. What is cut in the middle gets a key at the cut. */
function sliceKeys(animated: Animated, a: number, b: number): Animated {
  const { keys } = animated;
  if (!keys.length) return animated;
  const inside = keys.filter((key) => key.at >= a - CLOSE && key.at <= b + CLOSE).map((key) => ({ ...key, at: Math.max(0, key.at - a) }));
  const before = keys.findLast((key) => key.at < a - CLOSE);
  const after = keys.find((key) => key.at > b + CLOSE);
  // Half of a curve that is slow at both ends is one that is slow at one end.
  if (before && !(inside[0]?.at < CLOSE)) inside.unshift({ at: 0, value: valueAt(animated, a), ease: before.ease === "inOut" ? "out" : before.ease });
  if (after && inside.length && !(b - a - inside.at(-1)!.at < CLOSE)) {
    const last = inside.at(-1)!;
    if (last.ease === "inOut") inside[inside.length - 1] = { ...last, ease: "in" };
    inside.push({ at: b - a, value: valueAt(animated, b), ease: "linear" });
  }
  return inside.length ? { ...animated, keys: inside } : still(valueAt(animated, a));
}

export const MOVING = ["x", "y", "scale", "rotation", "opacity"] as const;
export type Moving = (typeof MOVING)[number];

/** Changes everything on a clip that can have keys. */
export function mapAnimated(clip: PictureClip, change: (animated: Animated) => Animated): PictureClip {
  const next: PictureClip = { ...clip };
  for (const name of MOVING) next[name] = change(clip[name]);
  if (clip.effects.length) next.effects = clip.effects.map((effect) => ({ ...effect, params: Object.fromEntries(Object.entries(effect.params).map(([id, animated]) => [id, change(animated)])) }));
  return next;
}

/**
 * Only what is there between `a` and `b`, seconds after the start of the clip. Both may lie outside of
 * it, to bring back what was trimmed before.
 */
export function slice<C extends AnyClip>(clip: C, a: number, b: number): C {
  const length = b - a;
  const from = isEndless(clip) ? clip.from : Math.max(0, clip.reverse ? clip.from + (clip.length - b) * clip.speed : clip.from + a * clip.speed);
  const base = { ...clip, start: clip.start + a, length, from };
  if (isPicture(clip)) {
    const next = mapAnimated(base as PictureClip, (animated) => sliceKeys(animated, a, b));
    return { ...next, enter: a <= CLOSE ? clip.enter : null, leave: b >= clip.length - CLOSE ? clip.leave : null } as C;
  }
  const { points } = clip;
  const inner = points.filter(([at]) => at > a + CLOSE && at < b - CLOSE).map(([at, level]): [number, number] => [at - a, level]);
  return {
    ...base,
    points: points.length ? [[0, lineAt(points, a)], ...inner, [length, lineAt(points, b)]] : [],
    fadeIn: a <= CLOSE ? Math.min(clip.fadeIn, length) : 0,
    fadeOut: b >= clip.length - CLOSE ? Math.min(clip.fadeOut, length) : 0,
  } as C;
}

/** How far the edges of a clip can move out, in seconds of the project. */
export function roomOf(clip: AnyClip, duration: number): [before: number, after: number] {
  if (isEndless(clip)) return [clip.start, Infinity];
  const rest = Math.max(0, duration - clip.from - clip.length * clip.speed);
  const [before, after] = clip.reverse ? [rest, clip.from] : [clip.from, rest];
  return [Math.min(clip.start, before / clip.speed), after / clip.speed];
}

/** Moves the edges of a clip, as far as its recording goes. Fades and transitions stay. */
export function trim<C extends AnyClip>(clip: C, start: number, end: number, duration: number): C {
  const [before, after] = roomOf(clip, duration);
  const a = Math.min(Math.max(start - clip.start, -before), clip.length - LEAST);
  const b = Math.max(Math.min(end - clip.start, clip.length + after), a + LEAST);
  const next = slice(clip, a, b);
  if (isPicture(clip)) return { ...next, enter: clip.enter, leave: clip.leave };
  return { ...next, fadeIn: Math.min(clip.fadeIn, next.length), fadeOut: Math.min(clip.fadeOut, next.length) };
}

/** Shows another part of the recording in the same place. `by` is in seconds of the project. */
export function slip<C extends AnyClip>(clip: C, by: number, duration: number): C {
  if (isEndless(clip)) return clip;
  const most = Math.max(0, duration - clip.length * clip.speed);
  return { ...clip, from: Math.min(most, Math.max(0, clip.from + by * clip.speed * (clip.reverse ? -1 : 1))) };
}

/** Another speed. It then takes up more or less room. */
export function faster<C extends AnyClip>(clip: C, speed: number): C {
  if (isEndless(clip)) return clip;
  const next = Math.min(FASTEST, Math.max(SLOWEST, speed));
  const factor = clip.speed / next;
  const length = Math.max(LEAST, whole(clip.length * factor));
  if (isPicture(clip)) return { ...mapAnimated(clip, (animated) => stretchKeys(animated, factor)), length, speed: next } as C;
  return {
    ...clip, length, speed: next, fadeIn: Math.min(clip.fadeIn, length), fadeOut: Math.min(clip.fadeOut, length),
    points: clip.points.map(([at, level]): [number, number] => [at * factor, level]),
  };
}
const stretchKeys = (animated: Animated, by: number): Animated => (animated.keys.length ? { ...animated, keys: animated.keys.map((key) => ({ ...key, at: key.at * by })) } : animated);

/** For when a recording turns out to be longer or shorter than it seemed. Clips up to its end follow. */
export function remeasure<C extends AnyClip>(clip: C, before: number, now: number): C {
  const end = clip.from + clip.length * clip.speed;
  if (isEndless(clip) || end < Math.min(before, now) - 0.001) return clip;
  return { ...clip, length: Math.max(LEAST, whole((now - clip.from) / clip.speed)) };
}

// The clips of a track ---------------------------------------------------------------------------------

/** Names for the links of the halves behind a cut, so that they stay together. */
export type Links = Map<Id, Id>;

const relink = (link: Id | null, links: Links): Id | null => {
  if (!link) return null;
  if (!links.has(link)) links.set(link, newId());
  return links.get(link)!;
};

/** Cuts clips in two at a moment. The first half keeps its id. */
export function splitAt<C extends AnyClip>(clips: C[], at: number, links: Links = new Map(), only?: Set<Id>): C[] {
  if (!clips.some((clip) => canSplit(clip, at) && (!only || only.has(clip.id)))) return clips;
  return clips.flatMap((clip) => {
    if (!canSplit(clip, at) || (only && !only.has(clip.id))) return [clip];
    const inside = at - clip.start;
    return [slice(clip, 0, inside), { ...slice(clip, inside, clip.length), id: newId(), link: relink(clip.link, links) }];
  });
}
export const canSplit = (clip: AnyClip, at: number) => at - clip.start >= LEAST && endOf(clip) - at >= LEAST;

/** What lies between two moments, and what does not. */
export function divide<C extends AnyClip>(clips: C[], from: number, to: number, links: [Links, Links] = [new Map(), new Map()]): { inside: C[]; outside: C[] } {
  const pieces = splitAt(splitAt(clips, from, links[0]), to, links[1]);
  return { inside: pieces.filter((clip) => within(clip, from, to)), outside: pieces.filter((clip) => !within(clip, from, to)) };
}

export const shift = <C extends AnyClip>(clips: C[], by: number, after = -Infinity): C[] =>
  by === 0 ? clips : clips.map((clip) => (clip.start >= after - CLOSE ? { ...clip, start: Math.max(0, whole(clip.start + by)) } : clip));

/** Takes out a stretch. `close` pulls the rest together. */
export function cutOut<C extends AnyClip>(clips: C[], from: number, to: number, close: boolean, links?: [Links, Links]): C[] {
  const { inside, outside } = divide(clips, from, to, links);
  const rest = inside.length ? outside : clips;
  return close ? shift(rest, from - to, to) : rest;
}

/** Makes room at a moment, in the middle of a clip if need be. */
export const makeRoom = <C extends AnyClip>(clips: C[], at: number, length: number, links?: Links): C[] => shift(splitAt(clips, at, links), length, at);

/** Pulls everything after a moment closer, but never onto what comes before. */
export function pull<C extends AnyClip>(clips: C[], at: number, by: number): C[] {
  const later = clips.filter((clip) => clip.start >= at - CLOSE);
  if (!later.length) return clips;
  const wall = Math.max(0, ...clips.filter((clip) => clip.start < at - CLOSE).map(endOf));
  return shift(clips, -Math.min(by, Math.max(0, Math.min(...later.map((clip) => clip.start)) - wall)), at);
}

/** The free place for something of this length that is closest to where it was wanted. */
export function nearestFree(clips: AnyClip[], start: number, length: number): number {
  if (isFree(clips, start, start + length)) return start;
  const places = [0, ...clips.map(endOf), ...clips.map((clip) => clip.start - length)].filter((at) => at >= -CLOSE && isFree(clips, at, at + length));
  return places.reduce((best, at) => (Math.abs(at - start) < Math.abs(best - start) ? at : best), Infinity);
}

/** Whether `next` goes on exactly where `clip` stops, and is the same in every other way. */
function continues(clip: AnyClip, next: AnyClip): boolean {
  if (Math.abs(endOf(clip) - next.start) > CLOSE || isPicture(clip) !== isPicture(next)) return false;
  const [from, to] = clip.reverse ? [clip.from, next.from + next.length * next.speed] : [clip.from + clip.length * clip.speed, next.from];
  if (!isEndless(clip) && Math.abs(from - to) > CLOSE) return false;
  const plain = ({ id: _, link: __, start: ___, length: ____, from: _____, ...rest }: AnyClip): object => rest;
  if (isPicture(clip) && isPicture(next)) return !clip.leave && !next.enter && same({ ...plain(clip), enter: null }, { ...plain(next), leave: null });
  const [a, b] = [clip as SoundClip, next as SoundClip];
  return !a.fadeOut && !b.fadeIn && same({ ...plain(a), fadeIn: 0, points: [] }, { ...plain(b), fadeOut: 0, points: [] });
}
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** Puts pieces that were only cut apart back together. */
export function join<C extends AnyClip>(clips: C[], ids: Set<Id>): C[] {
  const result: C[] = [];
  for (const clip of [...clips].sort((a, b) => a.start - b.start)) {
    const last = result.at(-1);
    if (!last || !ids.has(last.id) || !ids.has(clip.id) || !continues(last, clip)) {
      result.push(clip);
      continue;
    }
    const both = { ...last, length: last.length + clip.length, from: clip.reverse ? clip.from : last.from };
    if (isPicture(both)) both.leave = (clip as PictureClip).leave;
    else {
      const [a, b] = [last as SoundClip, clip as SoundClip];
      both.fadeOut = b.fadeOut;
      both.points = a.points.length || b.points.length ? [...(a.points.length ? a.points : [[0, 1] as [number, number]]), ...b.points.map(([at, level]): [number, number] => [at + a.length, level])] : [];
    }
    result[result.length - 1] = both;
  }
  return result.length === clips.length ? clips : result;
}

// The whole project ------------------------------------------------------------------------------------

/** Changes the tracks of a project. Those that come back as they were stay the same objects. */
export function mapTracks(project: Project, change: <T extends AnyTrack>(track: T, side: Side) => T): Project {
  const [pictures, sounds] = [project.pictures.map((track) => change(track, "pictures")), project.sounds.map((track) => change(track, "sounds"))];
  const isSame = pictures.every((track, at) => track === project.pictures[at]) && sounds.every((track, at) => track === project.sounds[at]);
  return isSame ? project : { ...project, pictures, sounds };
}

/** Changes the clips of a track, and keeps the track if there was nothing to change. */
export function withClips<T extends AnyTrack>(track: T, change: <C extends AnyClip>(clips: C[]) => C[]): T {
  const clips = change(track.clips as AnyClip[]);
  return clips === track.clips ? track : ({ ...track, clips } as T);
}

/** Changes some clips, wherever they are. */
export function mapClips(project: Project, ids: Set<Id>, change: <C extends AnyClip>(clip: C) => C): Project {
  return mapTracks(project, (track) => (track.clips.some((clip) => ids.has(clip.id)) ? withClips(track, (clips) => clips.map((clip) => (ids.has(clip.id) ? change(clip) : clip))) : track));
}

/** Tracks with sounds that belong to a picture. They have to go along when pictures move. */
const hasLinked = (track: AnyTrack) => track.clips.some((clip) => clip.link);

/** Takes clips away. `close` pulls together what comes after them. */
export function remove(project: Project, ids: Set<Id>, close: boolean): Project {
  const gone = clipsOf(project).filter((clip) => ids.has(clip.id));
  if (!gone.length) return project;
  const involved = new Set(tracksOf(project).filter((track) => track.clips.some((clip) => ids.has(clip.id))).map((track) => track.id));
  let next = mapTracks(project, (track) => (involved.has(track.id) ? withClips(track, (clips) => clips.filter((clip) => !ids.has(clip.id))) : track));
  if (!close) return next;
  // What is seen decides about the length of the gap. Sounds may reach a little further.
  const pictures = gone.filter(isPicture);
  for (const [from, to] of stretches(pictures.length ? pictures : gone).reverse()) next = closeGap(next, from, to, involved);
  return next;
}

/** The stretches that some clips cover together. */
export function stretches(clips: AnyClip[]): [number, number][] {
  const result: [number, number][] = [];
  for (const clip of [...clips].sort((a, b) => a.start - b.start)) {
    const last = result.at(-1);
    if (last && clip.start <= last[1] + CLOSE) last[1] = Math.max(last[1], endOf(clip));
    else result.push([clip.start, endOf(clip)]);
  }
  return result;
}

/**
 * Pulls together what comes after an empty stretch. Every picture goes along, so that a text stays with
 * what it is about, and so do sounds that belong to a picture. Music stays where it is.
 */
export function closeGap(project: Project, from: number, to: number, involved: Set<Id> = new Set()): Project {
  return mapTracks(project, (track, side) => {
    if (isLocked(track)) return track;
    if (side === "sounds") return involved.has(track.id) || hasLinked(track) ? withClips(track, (clips) => (clips.some((clip) => clip.start >= to - CLOSE) ? shift(clips, from - to, to) : clips)) : track;
    return withClips(track, (clips) => pull(clips, to, to - from));
  });
}

/** The opposite: everything from a moment on goes back. Only on `cut` tracks clips are cut for it. */
export function openGap(project: Project, at: number, length: number, cut: Set<Id>): Project {
  const links: Links = new Map();
  return mapTracks(project, (track, side) => {
    if (isLocked(track) || (side === "sounds" && !cut.has(track.id) && !hasLinked(track))) return track;
    const isCut = cut.has(track.id) || (side === "sounds" && hasLinked(track));
    return withClips(track, (clips) => (isCut ? makeRoom(clips, at, length, links) : clips.some((clip) => clip.start >= at - CLOSE) ? shift(clips, length, at) : clips));
  });
}

/** Trims one edge of some clips by the same time, as far as all of them can. */
export function trimBy(project: Project, ids: Set<Id>, side: "start" | "end", by: number, duration: (clip: AnyClip) => number): { project: Project; by: number } {
  const clips = clipsOf(project).filter((clip) => ids.has(clip.id));
  let [least, most] = [-Infinity, Infinity];
  for (const clip of clips) {
    const [before, after] = roomOf(clip, duration(clip));
    if (side === "start") [least, most] = [Math.max(least, -before), Math.min(most, clip.length - LEAST)];
    else [least, most] = [Math.max(least, LEAST - clip.length), Math.min(most, after)];
  }
  const real = whole(Math.min(most, Math.max(least, by)));
  const next = mapClips(project, ids, (clip) => (side === "start" ? trim(clip, clip.start + real, endOf(clip), duration(clip)) : trim(clip, clip.start, endOf(clip) + real, duration(clip))));
  return { project: next, by: real };
}

/** The same without leaving a gap, or running into the next clip. */
export function rippleTrim(project: Project, ids: Set<Id>, side: "start" | "end", by: number, duration: (clip: AnyClip) => number): { project: Project; by: number } {
  const clips = clipsOf(project).filter((clip) => ids.has(clip.id));
  if (!clips.length) return { project, by: 0 };
  const lead = clips.find(isPicture) ?? clips[0];
  const involved = new Set(tracksOf(project).filter((track) => track.clips.some((clip) => ids.has(clip.id))).map((track) => track.id));
  // The start stays in place for whoever looks at it, so room before the clip does not limit it.
  const far = 1e6;
  const moved = side === "start" ? mapTracks(project, (track) => withClips(track, (all) => shift(all, far))) : project;
  const trimmed = trimBy(moved, ids, side, by, duration);
  const longer = side === "start" ? -trimmed.by : trimmed.by;
  let next = trimmed.project;
  const end = endOf(lead);
  if (side === "start") {
    next = mapClips(next, ids, (clip) => ({ ...clip, start: clip.start - trimmed.by }));
    next = mapTracks(next, (track) => withClips(track, (all) => all.map((clip) => ({ ...clip, start: Math.max(0, whole(clip.start - far)) }))));
  }
  const push = <C extends AnyClip>(all: C[]) => all.map((clip) => (!ids.has(clip.id) && clip.start >= end - CLOSE ? { ...clip, start: Math.max(0, whole(clip.start + longer)) } : clip));
  next = mapTracks(next, (track, kind) => {
    if (isLocked(track) || (kind === "sounds" && !involved.has(track.id) && !hasLinked(track))) return track;
    if (involved.has(track.id) || kind === "sounds" || longer > 0) return withClips(track, push);
    return withClips(track, (all) => pull(all, end, -longer));
  });
  return { project: next, by: trimmed.by };
}

/** Moves the cut between two clips that touch. One gets longer and the other shorter. */
export function roll(project: Project, before: Set<Id>, after: Set<Id>, by: number, duration: (clip: AnyClip) => number): { project: Project; by: number } {
  const first = trimBy(project, before, "end", by, duration);
  const second = trimBy(project, after, "start", first.by, duration);
  const real = Math.abs(second.by) < Math.abs(first.by) ? second.by : first.by;
  return { project: trimBy(trimBy(project, before, "end", real, duration).project, after, "start", real, duration).project, by: real };
}

/** Another speed for some clips. What comes later moves along, so it neither overlaps nor gapes. */
export function withSpeed(project: Project, ids: Set<Id>, speed: (clip: AnyClip) => number): Project {
  return mapTracks(project, (track) => {
    if (!track.clips.some((clip) => ids.has(clip.id))) return track;
    return withClips(track, (clips) => {
      let moved = 0;
      return [...clips].sort((a, b) => a.start - b.start).map((clip) => {
        const start = Math.max(0, whole(clip.start + moved));
        if (!ids.has(clip.id)) return moved ? { ...clip, start } : clip;
        const next = { ...faster(clip, speed(clip)), start };
        moved += next.length - clip.length;
        return next;
      });
    });
  });
}

/**
 * Finds a place for clips that were put onto a track. A picture that would cover another one goes to a
 * free track above. A sound that reaches into its neighbour is blended with it, and one that would lie
 * on top of another goes to a track with room. New tracks are made if need be.
 */
export function settle(project: Project, ids: Set<Id>, makeSoundTrack: () => SoundTrack): Project {
  let { pictures, sounds } = project;
  for (const id of ids) {
    const at = pictures.findIndex((track) => track.clips.some((clip) => clip.id === id));
    if (at < 0) continue;
    const clip = pictures[at].clips.find((one) => one.id === id)!;
    const rest = pictures[at].clips.filter((one) => one.id !== id);
    if (isFree(rest, clip.start, endOf(clip))) continue;
    pictures = pictures.with(at, { ...pictures[at], clips: rest });
    const free = pictures.findIndex((track, index) => index > at && !track.locked && isFree(track.clips, clip.start, endOf(clip)));
    pictures = free < 0 ? [...pictures, newPictureTrack([clip])] : pictures.with(free, { ...pictures[free], clips: [...pictures[free].clips, clip] });
  }
  for (const id of ids) sounds = settleSound(sounds, id, makeSoundTrack);
  return pictures === project.pictures && sounds === project.sounds ? project : { ...project, pictures, sounds };
}

function settleSound(tracks: SoundTrack[], id: Id, makeTrack: () => SoundTrack): SoundTrack[] {
  const at = tracks.findIndex((track) => track.clips.some((clip) => clip.id === id));
  if (at < 0) return tracks;
  const clip = tracks[at].clips.find((other) => other.id === id)!;
  const others = tracks[at].clips.filter((other) => other.id !== id);
  const crossed = others.filter((other) => overlaps(other, clip.start, endOf(clip)));
  if (!crossed.length) return tracks;
  const covers = crossed.some((other) => within(other, clip.start, endOf(clip)) || within(clip, other.start, endOf(other)));
  if (!covers) {
    const blended = tracks[at].clips.map((other) => {
      const next = { ...other };
      for (const pair of crossed) {
        const [first, second] = pair.start < clip.start ? [pair, clip] : [clip, pair];
        const overlap = endOf(first) - second.start;
        if (other.id === first.id) next.fadeOut = overlap;
        if (other.id === second.id) next.fadeIn = overlap;
      }
      return next;
    });
    return tracks.with(at, { ...tracks[at], clips: blended });
  }
  const rest = tracks.with(at, { ...tracks[at], clips: others });
  const free = rest.findIndex((track, index) => index !== at && isFree(track.clips, clip.start, endOf(clip)));
  return free >= 0 ? rest.with(free, { ...rest[free], clips: [...rest[free].clips, clip] }) : rest.toSpliced(at + 1, 0, { ...makeTrack(), clips: [clip] });
}

/** Undoes the blending of `settle` before a sound is moved away again. */
export function unblend(clips: SoundClip[], ids: Set<Id>): SoundClip[] {
  if (!clips.some((clip) => ids.has(clip.id))) return clips;
  const near = (a: number, b: number) => Math.abs(a - b) < 0.001;
  return clips.map((clip) => {
    const next = { ...clip };
    for (const other of clips) {
      if (other === clip || ids.has(other.id) === ids.has(clip.id)) continue;
      const [first, second] = other.start < clip.start ? [other, clip] : [clip, other];
      const overlap = endOf(first) - second.start;
      if (overlap <= CLOSE || !near(first.fadeOut, overlap) || !near(second.fadeIn, overlap)) continue;
      if (clip === first) next.fadeOut = 0;
      else next.fadeIn = 0;
    }
    return next;
  });
}

/**
 * Takes clips from where they are and puts them between two others of a track, at the cut closest to
 * `at`. If they were on it already, the gap that they leave is closed.
 */
export function reorder(project: Project, ids: Set<Id>, track: Id, at: number): Project {
  const moved = clipsOf(project).filter((clip) => ids.has(clip.id));
  const lead = moved.find(isPicture) ?? moved[0];
  if (!lead) return project;
  const pictures = moved.filter(isPicture);
  const spans = stretches(pictures.length ? pictures : moved);
  const length = spans.reduce((sum, [from, to]) => sum + to - from, 0);
  const homes = new Map(tracksOf(project).flatMap((one) => one.clips.filter((clip) => ids.has(clip.id)).map((clip) => [clip.id, one.id])));
  const leadHome = homes.get(lead.id);
  const stays = leadHome === track;
  // Where the pointer is once the gaps are gone.
  const gone = stays ? spans.reduce((sum, [from, to]) => sum + Math.max(0, Math.min(at, to) - from), 0) : 0;
  let next = remove(project, ids, stays);
  const target = tracksOf(next).find((one) => one.id === track);
  if (!target) return project;
  const cuts = target.clips.length ? [target.clips[0].start, ...target.clips.map(endOf)] : [0];
  const place = cuts.reduce((best, cut) => (Math.abs(cut - (at - gone)) < Math.abs(best - (at - gone)) ? cut : best));
  next = openGap(next, place, length, new Set([track]));
  /** Several that were apart come to lie next to each other. */
  const packed = (start: number) => {
    let before = 0;
    for (const [from, to] of spans) {
      if (start < to - CLOSE) return before + start - from;
      before += to - from;
    }
    return before;
  };
  return mapTracks(next, (one) => {
    const mine = moved.filter((clip) => (homes.get(clip.id) === leadHome ? track : homes.get(clip.id)) === one.id);
    return mine.length ? withClips(one, (clips) => [...clips, ...(mine as typeof clips).map((clip) => ({ ...clip, start: Math.max(0, whole(place + packed(clip.start))) }))]) : one;
  });
}

/** Pictures in the order of time, as the rest of the program expects them. */
export function ordered(project: Project): Project {
  const isSorted = (clips: PictureClip[]) => clips.every((clip, at) => !at || clips[at - 1].start <= clip.start);
  if (project.pictures.every((track) => isSorted(track.clips))) return project;
  return { ...project, pictures: project.pictures.map((track) => (isSorted(track.clips) ? track : { ...track, clips: [...track.clips].sort((a, b) => a.start - b.start) })) };
}

/** The media that a clip plays, without the number of its sound. */
export const sourceOf = (clip: AnyClip): Id | null => (isPicture(clip) ? (clip.content.type === "media" ? clip.content.media : null) : clip.media.slice(0, clip.media.lastIndexOf(".")));

/** New ids for copies, with links that hold among them only. */
export function copied<C extends AnyClip>(clip: C, by: number, links: Links): C {
  return { ...clip, id: newId(), link: relink(clip.link, links), start: whole(clip.start + by) };
}

// Keys -------------------------------------------------------------------------------------------------

const SAME_KEY = 0.004;
export const keyNear = (animated: Animated, at: number, near = SAME_KEY) => animated.keys.findIndex((key) => Math.abs(key.at - at) < near);

/** Sets a value. Once something moves, that means a key at this moment. */
export function setValue(animated: Animated, at: number, value: number): Animated {
  if (!animated.keys.length) return { ...animated, value };
  const index = keyNear(animated, at);
  if (index >= 0) return { ...animated, keys: animated.keys.with(index, { ...animated.keys[index], value }) };
  return addKey(animated, at, value);
}

export function addKey(animated: Animated, at: number, value = valueAt(animated, at)): Animated {
  const ease = animated.keys.findLast((key) => key.at < at)?.ease ?? "inOut";
  return { ...animated, keys: [...animated.keys, { at, value, ease }].sort((a, b) => a.at - b.at) };
}

/** Without its last key it stands still at the value it had. */
export function dropKey(animated: Animated, index: number): Animated {
  const keys = animated.keys.toSpliced(index, 1);
  return keys.length ? { ...animated, keys } : { value: animated.keys[index].value, keys };
}

export const patchKey = (animated: Animated, index: number, patch: Partial<Key>): Animated => ({ ...animated, keys: animated.keys.with(index, { ...animated.keys[index], ...patch }).sort((a, b) => a.at - b.at) });

/** Every moment at which something of a clip has a key. */
export function keyTimes(clip: PictureClip): number[] {
  const times: number[] = [];
  const look = ({ keys }: Animated) => keys.forEach((key) => times.some((at) => Math.abs(at - key.at) < SAME_KEY) || times.push(key.at));
  MOVING.forEach((name) => look(clip[name]));
  clip.effects.forEach((effect) => Object.values(effect.params).forEach(look));
  return times.sort((a, b) => a - b);
}

/** Cuts a stretch out of some tracks. `close` pulls the rest of the project together. */
export function cutStretch(project: Project, from: number, to: number, tracks: Set<Id>, close: boolean): Project {
  const links: [Links, Links] = [new Map(), new Map()];
  const next = mapTracks(project, (track) => (tracks.has(track.id) && !isLocked(track) ? withClips(track, (clips) => cutOut(clips, from, to, false, links)) : track));
  return close ? closeGap(next, from, to, tracks) : next;
}

/** Leaves only a stretch, and moves it to the start. */
export function keepStretch(project: Project, from: number, to: number): Project {
  const links: [Links, Links] = [new Map(), new Map()];
  const next = mapTracks(project, (track) => withClips(track, (clips) => shift(divide(clips, from, to, links).inside, -from)));
  return { ...next, markers: project.markers.filter((marker) => marker.at >= from && marker.at <= to).map((marker) => ({ ...marker, at: marker.at - from })) };
}

/** Holds the picture of a clip for a while. What comes later waits. */
export function freeze(project: Project, id: Id, at: number, length: number): { project: Project; id: Id } | null {
  const clip = clipsOf(project).find((one) => one.id === id);
  if (!clip || !isPicture(clip) || !isMedia(clip) || clip.freeze || at < clip.start || at > endOf(clip)) return null;
  const local = at - clip.start;
  const group = withLinked(project, [id]);
  const home = project.pictures.find((track) => track.clips.includes(clip))!;
  const cut = new Set(tracksOf(project).filter((track) => track.clips.some((one) => group.has(one.id))).map((track) => track.id));
  const next = openGap(project, at, length, cut);
  const held: PictureClip = {
    ...mapAnimated(clip, (animated) => still(valueAt(animated, local))), id: newId(), link: null, start: at, length, speed: 1, reverse: false, freeze: true, enter: null, leave: null,
    from: Math.max(0, sourceAt(clip, Math.min(local, clip.length - 0.001))),
  };
  return { project: { ...next, pictures: next.pictures.map((track) => (track.id === home.id ? { ...track, clips: [...track.clips, held] } : track)) }, id: held.id };
}
